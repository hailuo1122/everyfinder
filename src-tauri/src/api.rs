//! 本地 API：给 MCP / AI 工具调用 EveryFinder 的文件能力。
//! 只监听 127.0.0.1 随机端口，URL 里需要一次性 token；
//! token 与端口写到 %APPDATA%\EveryFinder\bridge.json 供 MCP 进程读取。

use crate::{audit, content, drives, fsx, index::{self, SearchIndex}, insight, ops, query, settings, usn};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::AppHandle;

#[derive(Serialize, Deserialize)]
struct Bridge {
    port: u16,
    token: String,
}

struct ApiState {
    app: AppHandle,
    index: Arc<RwLock<SearchIndex>>,
}

static STATE: OnceLock<ApiState> = OnceLock::new();

fn bridge_path() -> Option<PathBuf> {
    std::env::var("APPDATA")
        .ok()
        .map(|p| PathBuf::from(p).join("EveryFinder").join("bridge.json"))
}

pub fn start(app: AppHandle, index: Arc<RwLock<SearchIndex>>) {
    if !settings::current().api_enabled {
        return;
    }
    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(l) => l,
        Err(e) => { eprintln!("本地 API 启动失败：{e}"); return; }
    };
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let token = format!("{:x}{:x}", nanos, std::process::id());

    if let Some(path) = bridge_path() {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string(&Bridge { port, token: token.clone() }) {
            let _ = std::fs::write(path, json);
        }
    }
    let _ = STATE.set(ApiState { app, index });

    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let token = token.clone();
            std::thread::spawn(move || serve(stream, &token));
        }
    });
}

fn arg_str(args: &Value, key: &str) -> Result<String, String> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| format!("缺少参数 {key}"))
}

fn arg_opt_u64(args: &Value, key: &str) -> Option<u64> {
    args.get(key).and_then(Value::as_u64)
}

fn arg_strings(args: &Value, key: &str) -> Result<Vec<String>, String> {
    let v = args.get(key).and_then(Value::as_array).ok_or_else(|| format!("缺少参数 {key}"))?;
    Ok(v.iter().filter_map(Value::as_str).map(str::to_string).collect())
}

#[derive(Serialize)]
struct BundleItem {
    path: String,
    reason: String,
    size: u64,
    modified: i64,
    hits: Vec<content::ContentHit>,
    snippet: Option<String>,
}

/// 把「文件名命中 + 文件内容命中」合成一份上下文包，AI 一次调用就能拿到相关材料。
fn context_bundle(state: &ApiState, q: &str, dir: &str, max_files: usize) -> Result<Value, String> {
    let mut items: Vec<BundleItem> = Vec::new();
    {
        let g = state.index.read().map_err(|e| e.to_string())?;
        for h in query::search(&g, q, max_files * 2) {
            let path = h.path;
            let snippet = content::read_lines(std::path::Path::new(&path), 1, 12, 64 * 1024)
                .ok()
                .map(|s| s.text);
            items.push(BundleItem {
                path,
                reason: "name".into(),
                size: h.size,
                modified: h.modified,
                hits: Vec::new(),
                snippet,
            });
        }
    }
    let root = PathBuf::from(dir);
    if root.is_dir() {
        for hit in content::grep(&root, q, None, max_files * 4, max_files * 20, 2 * 1024 * 1024) {
            if let Some(item) = items.iter_mut().find(|i| i.path == hit.path) {
                item.hits.push(hit);
                if item.reason == "name" { item.reason = "both".into(); }
            } else {
                items.push(BundleItem {
                    path: hit.path.clone(),
                    reason: "content".into(),
                    size: fs::metadata(&hit.path).map(|m| m.len()).unwrap_or(0),
                    modified: 0,
                    hits: vec![hit],
                    snippet: None,
                });
            }
        }
    }
    items.sort_by(|a, b| {
        let rank = |r: &str| match r { "both" => 2, "name" => 1, _ => 0 };
        rank(&b.reason).cmp(&rank(&a.reason)).then(b.hits.len().cmp(&a.hits.len()))
    });
    items.truncate(max_files);
    Ok(json!({ "query": q, "dir": dir, "count": items.len(), "items": items }))
}

/// AI 可以先问「如果这么做会发生什么」，不真正动文件
fn dry_run(method: &str, args: &Value) -> Value {
    json!({
        "dryRun": true,
        "method": method,
        "plan": match method {
            "copy" | "move" => json!({
                "action": method,
                "sources": arg_strings(args, "sources").unwrap_or_default(),
                "dstDir": arg_str(args, "dstDir").unwrap_or_default(),
                "strategy": arg_str(args, "strategy").unwrap_or_else(|_| "keep-both".into()),
            }),
            "trash" => json!({ "action": "trash", "paths": arg_strings(args, "paths").unwrap_or_default() }),
            "rename" => json!({
                "action": "rename",
                "from": arg_str(args, "from").unwrap_or_default(),
                "to": arg_str(args, "to").unwrap_or_default(),
            }),
            "create_folder" => json!({
                "action": "create_folder",
                "parent": arg_str(args, "parent").unwrap_or_default(),
                "name": arg_str(args, "name").unwrap_or_default(),
            }),
            "hex_write" => json!({
                "action": "hex_write",
                "path": arg_str(args, "path").unwrap_or_default(),
                "offset": arg_opt_u64(args, "offset").unwrap_or(0),
                "bytes": arg_str(args, "data").map(|s| s.len() * 3 / 4).unwrap_or(0),
            }),
            "open" => json!({ "action": "open", "path": arg_str(args, "path").unwrap_or_default(), "warning": "EXE 会被执行" }),
            _ => json!({ "action": method }),
        }
    })
}

fn dispatch(method: &str, args: &Value, state: &ApiState) -> Result<Value, String> {
    if args.get("dryRun").and_then(Value::as_bool) == Some(true) {
        return Ok(dry_run(method, args));
    }
    match method {
        "status" => {
            let g = state.index.read().map_err(|e| e.to_string())?;
            Ok(json!({
                "phase": match g.phase { index::Phase::Idle => "idle", index::Phase::Scanning => "scanning", index::Phase::Ready => "ready" },
                "indexed": g.records.len(),
                "dirs": g.dir_paths.len(),
                "truncated": g.truncated,
                "mode": if usn::JOURNAL_ACTIVE.load(std::sync::atomic::Ordering::SeqCst) { "live" } else { "snapshot" },
                "journalVolumes": usn::JOURNAL_VOLUMES.load(std::sync::atomic::Ordering::SeqCst),
                "lastActivity": usn::LAST_ACTIVITY_MS.load(std::sync::atomic::Ordering::SeqCst),
            }))
        }
        "list_drives" => Ok(json!(drives::list_drives())),
        "user_folders" => Ok(json!(fsx::user_folders())),
        "list_dir" => Ok(json!(fsx::list_dir(arg_str(args, "path")?)?)),
        "analyze" => {
            let action = arg_str(args, "action")?;
            let dir = PathBuf::from(arg_str(args, "path")?);
            let max = arg_opt_u64(args, "maxFiles").unwrap_or(3000) as usize;
            match action.as_str() {
                "outline" => Ok(json!(insight::outline(&dir)?)),
                "project" => Ok(json!(insight::project_scan(&dir, max))),
                "dedupe" => Ok(json!(insight::dedupe(
                    &dir, max, arg_opt_u64(args, "minSize").unwrap_or(64 * 1024),
                ))),
                "space" => Ok(json!(insight::space(&dir, max))),
                _ => Err(format!("未知的 analyze 动作：{action}")),
            }
        }
        "grep" => {
            let q = arg_str(args, "q")?;
            let dir = arg_str(args, "dir")
                .unwrap_or_else(|_| std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\".into()));
            let max_hits = arg_opt_u64(args, "maxHits").unwrap_or(50) as usize;
            let ext = arg_str(args, "ext").ok();
            Ok(json!(content::grep(
                std::path::Path::new(&dir), &q, ext.as_deref(),
                max_hits, max_hits.saturating_mul(100), 2 * 1024 * 1024,
            )))
        }
        "read_file" => {
            let path = arg_str(args, "path")?;
            let start = arg_opt_u64(args, "start").unwrap_or(1) as usize;
            let count = arg_opt_u64(args, "count").unwrap_or(80) as usize;
            let max = arg_opt_u64(args, "maxBytes").unwrap_or(2 * 1024 * 1024);
            Ok(json!(content::read_lines(std::path::Path::new(&path), start, count, max)?))
        }
        "context" => {
            let q = arg_str(args, "q")?;
            let dir = arg_str(args, "dir")
                .unwrap_or_else(|_| std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\".into()));
            let max_files = arg_opt_u64(args, "maxFiles").unwrap_or(12) as usize;
            context_bundle(state, &q, &dir, max_files)
        }
        "search" => {
            let q = arg_str(args, "q")?;
            let limit = arg_opt_u64(args, "limit").unwrap_or(100) as usize;
            let g = state.index.read().map_err(|e| e.to_string())?;
            Ok(json!(query::search(&g, &q, limit)))
        }
        "open" => { fsx::open_path(arg_str(args, "path")?)?; Ok(json!({"ok": true})) }
        "reveal" => { fsx::reveal_in_explorer(arg_str(args, "path")?)?; Ok(json!({"ok": true})) }
        "properties" => {
            let p = tauri::async_runtime::block_on(fsx::get_properties(arg_str(args, "path")?))?;
            Ok(json!(p))
        }
        "create_folder" => Ok(json!(fsx::create_folder(arg_str(args, "parent")?, arg_str(args, "name")?)?)),
        "rename" => { fsx::rename_path(arg_str(args, "from")?, arg_str(args, "to")?)?; Ok(json!({"ok": true})) }
        "trash" => {
            for p in arg_strings(args, "paths")? { fsx::trash_path(p)?; }
            Ok(json!({"ok": true}))
        }
        "copy" | "move" => {
            let r = ops::transfer_batch(
                state.app.clone(),
                arg_strings(args, "sources")?,
                arg_str(args, "dstDir")?,
                if method == "copy" { "copy" } else { "move" }.into(),
                Some(arg_str(args, "strategy").unwrap_or_else(|_| "keep-both".into())),
            )?;
            Ok(json!(r))
        }
        "undo" => Ok(json!(ops::undo_last()?)),
        "hex_read" => Ok(json!(fsx::read_hex_preview(
            arg_str(args, "path")?,
            arg_opt_u64(args, "offset"),
            arg_opt_u64(args, "maxBytes").map(|n| n as usize),
        )?)),
        "hex_write" => {
            fsx::write_hex_patch(arg_str(args, "path")?, arg_opt_u64(args, "offset").unwrap_or(0), arg_str(args, "data")?)?;
            Ok(json!({"ok": true}))
        }
        _ => Err(format!("未知的方法：{method}")),
    }
}

fn read_request(stream: &mut TcpStream) -> Option<(String, String)> {
    let mut raw = Vec::new();
    let mut buf = [0u8; 8192];
    let header_end;
    loop {
        let n = stream.read(&mut buf).ok()?;
        if n == 0 { return None; }
        raw.extend_from_slice(&buf[..n]);
        if let Some(p) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            header_end = p + 4;
            break;
        }
        if raw.len() > 1024 * 1024 { return None; }
    }
    let head = String::from_utf8_lossy(&raw[..header_end]).into_owned();
    let len = head
        .lines()
        .find(|l| l.to_ascii_lowercase().starts_with("content-length:"))
        .and_then(|l| l.split_once(':'))
        .and_then(|x| x.1.trim().parse::<usize>().ok())
        .unwrap_or(0);
    while raw.len() < header_end + len {
        let n = match stream.read(&mut buf) { Ok(n) => n, Err(_) => break };
        if n == 0 { break; }
        raw.extend_from_slice(&buf[..n]);
    }
    let body = String::from_utf8_lossy(&raw[header_end..(header_end + len).min(raw.len())]).into_owned();
    Some((head, body))
}

fn serve(mut stream: TcpStream, token: &str) {
    let Some((head, body)) = read_request(&mut stream) else { return };
    let first = head.lines().next().unwrap_or("");
    let uri = first.split_whitespace().nth(1).unwrap_or("");
    let rest = uri.trim_start_matches('/');
    let (tok, method) = match rest.split_once('/') {
        Some(x) => x,
        None => { write_json(&mut stream, &json!({"ok":false,"error":"bad request"})); return; }
    };
    if tok != token {
        write_json(&mut stream, &json!({"ok":false,"error":"invalid token"}));
        return;
    }
    let args: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
    let state = match STATE.get() {
        Some(s) => s,
        None => { write_json(&mut stream, &json!({"ok":false,"error":"API 未就绪"})); return; }
    };
    let result = dispatch(method, &args, state);
    let entry_ok = result.is_ok();
    let detail = match &result {
        Ok(v) => v.to_string().chars().take(400).collect(),
        Err(e) => e.clone(),
    };
    audit::record(method, &body, entry_ok, &detail);
    let response = match result {
        Ok(data) => json!({"ok": true, "data": data}),
        Err(e) => json!({"ok": false, "error": e}),
    };
    write_json(&mut stream, &response);
}

fn write_json(stream: &mut TcpStream, value: &Value) {
    let body = value.to_string();
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body.as_bytes());
    let _ = stream.flush();
}

#[tauri::command]
pub fn api_info() -> Value {
    let bridge = bridge_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str::<Bridge>(&s).ok());
    json!({
        "enabled": settings::current().api_enabled,
        "port": bridge.as_ref().map(|b| b.port),
        "token": bridge.as_ref().map(|b| b.token.clone()),
    })
}

/// MCP 进程用：读取桥接文件并调用 API
pub fn call(method: &str, args: Value) -> Result<Value, String> {
    let bridge: Bridge = serde_json::from_str(
        &std::fs::read_to_string(bridge_path().ok_or_else(|| "找不到桥接配置，先启动 EveryFinder".to_string())?)
            .map_err(|e| format!("读不到桥接配置：{e}"))?,
    ).map_err(|e| format!("桥接配置坏了：{e}"))?;
    let mut stream = TcpStream::connect(("127.0.0.1", bridge.port))
        .map_err(|_| "EveryFinder 没在运行，先打开它".to_string())?;
    let body = args.to_string();
    let req = format!(
        "POST /{}/{} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        bridge.token, method, body.len(), body
    );
    stream.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).map_err(|e| e.to_string())?;
    let pos = raw.windows(4).position(|w| w == b"\r\n\r\n").ok_or_else(|| "API 返回格式不对".to_string())? + 4;
    let value: Value = serde_json::from_slice(&raw[pos..]).map_err(|e| e.to_string())?;
    if value.get("ok").and_then(Value::as_bool) == Some(true) {
        Ok(value.get("data").cloned().unwrap_or(Value::Null))
    } else {
        Err(value.get("error").and_then(Value::as_str).unwrap_or("调用失败").to_string())
    }
}
