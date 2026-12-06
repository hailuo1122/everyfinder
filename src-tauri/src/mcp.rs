//! MCP（Model Context Protocol）stdio 服务端。
//! 用 `--mcp` 启动同一个 exe 即可作为一个 MCP server 接入 AI 客户端。
//! 工具调用通过本地 API 转发给正在运行的 EveryFinder，共享它的索引与窗口。

use crate::api;
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};

fn tool(name: &str, desc: &str, props: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": desc,
        "inputSchema": { "type": "object", "properties": props, "required": required }
    })
}

fn tools() -> Vec<Value> {
    let p = |t: &str| json!({ "type": t });
    vec![
        tool("status", "EveryFinder 索引状态：是否扫完、收录多少文件", json!({}), &[]),
        tool("search", "按文件名极速搜索（支持拼音、ext:、size:），适合知道名字但不知道路径", json!({ "q": p("string"), "limit": p("integer") }), &["q"]),
        tool("grep", "按文件内容全文检索，返回路径、行号与命中行；找代码/TODO/配置首选", json!({ "q": p("string"), "dir": p("string"), "ext": p("string"), "maxHits": p("integer") }), &["q"]),
        tool("read_file", "按行读取文件内容，返回带行号的文本，可直接引用", json!({ "path": p("string"), "start": p("integer"), "count": p("integer") }), &["path"]),
        tool("context", "上下文打包：文件名命中 + 内容命中合并，一次返回相关文件、命中行和片段", json!({ "q": p("string"), "dir": p("string"), "maxFiles": p("integer") }), &["q"]),
        tool("hex_read", "按偏移量读取二进制字节（base64 + 总长度）。agent 自带的文本写入做不到这个", json!({ "path": p("string"), "offset": p("integer"), "maxBytes": p("integer") }), &["path"]),
        tool("hex_write", "把字节写回二进制文件的指定偏移（data 为 base64）。agent 自带的文本写入做不到；先 dryRun 再执行", json!({ "path": p("string"), "offset": p("integer"), "data": p("string"), "dryRun": p("boolean") }), &["path", "data"]),
        tool("analyze", "项目级分析：outline=代码结构图（函数/类/import）、project=项目概览（语言分布/README/入口）、dedupe=重复文件、space=目录空间占用。只返回结论，不吐出整坨源码", json!({
            "action": { "type": "string", "enum": ["outline", "project", "dedupe", "space"] },
            "path": p("string"), "maxFiles": p("integer"), "minSize": p("integer")
        }), &["action", "path"]),
        tool("undo", "撤销 EveryFinder 最近一次重命名/移动（最多回退 50 步）", json!({}), &[]),
        // 通用 CRUD 合并成一个工具，不跟 agent 自带的文件工具抢名额；仅为 GUI 协同（进度/回收站/撤销）保留
        tool("fs_action", "通用文件动作（list_dir/open/reveal/properties/create_folder/rename/copy/move/trash）。普通读写请优先用你自己的文件工具；这个主要用于与 EveryFinder GUI 协同。可传 dryRun:true 预演", json!({
            "action": { "type": "string", "enum": ["list_dir", "list_drives", "user_folders", "open", "reveal", "properties", "create_folder", "rename", "copy", "move", "trash"] },
            "path": p("string"), "paths": { "type": "array", "items": p("string") },
            "sources": { "type": "array", "items": p("string") }, "dstDir": p("string"),
            "parent": p("string"), "name": p("string"), "from": p("string"), "to": p("string"),
            "strategy": p("string"), "dryRun": p("boolean")
        }), &["action"]),
    ]
}

fn resources() -> Vec<Value> {
    vec![json!({
        "uriTemplate": "ef:///{path}",
        "name": "EveryFinder 文件",
        "description": "把本机文件作为 MCP resource 读取，路径形如 ef:///C:/Users/me/a.txt",
        "mimeType": "text/plain"
    })]
}

fn read_resource(params: Option<&Value>) -> Value {
    let uri = params
        .and_then(|p| p.get("uri"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let Some(path) = uri.strip_prefix("ef:///") else {
        return json!({ "contents": [], "error": "只支持 ef:/// 开头的资源" });
    };
    match api::call("read_file", json!({ "path": path.replace('/', "\\"), "start": 1, "count": 2000 })) {
        Ok(v) => json!({
            "contents": [{
                "uri": uri,
                "mimeType": "text/plain",
                "text": v.get("text").and_then(Value::as_str).unwrap_or("")
            }]
        }),
        Err(e) => json!({ "contents": [], "error": e }),
    }
}

fn prompts() -> Vec<Value> {
    vec![
        json!({
            "name": "codebase_overview",
            "description": "快速摸清一个代码库的结构和入口",
            "arguments": [{ "name": "dir", "description": "代码库目录", "required": true }]
        }),
        json!({
            "name": "find_todos",
            "description": "找出项目里所有 TODO / FIXME / HACK",
            "arguments": [{ "name": "dir", "description": "目录", "required": true }]
        }),
        json!({
            "name": "trace_symbol",
            "description": "定位某个函数/类/配置项在哪里定义和使用",
            "arguments": [{ "name": "symbol", "description": "符号名", "required": true }]
        }),
        json!({
            "name": "disk_cleanup",
            "description": "分析磁盘占用，找出最该清理的目录",
            "arguments": []
        }),
    ]
}

fn get_prompt(params: Option<&Value>) -> Value {
    let Some(params) = params else { return json!({ "messages": [] }) };
    let name = params.get("name").and_then(Value::as_str).unwrap_or("");
    let arg = |k: &str| -> String {
        params.get("arguments").and_then(|a| a.get(k)).and_then(Value::as_str).unwrap_or("").to_string()
    };
    let text = match name {
        "codebase_overview" => format!(
            "用 EveryFinder 的 list_dir / grep / read_file 工具分析 `{}`：先列出顶层结构，找出 README、构建文件和入口文件，再读它们，最后用不超过 200 字总结这个项目是做什么的、技术栈是什么、从哪里开始读。",
            arg("dir")
        ),
        "find_todos" => format!(
            "用 EveryFinder 的 grep 工具在 `{}` 里搜索 TODO、FIXME、HACK、XXX，按文件分组列出位置（路径:行号）和内容，并按紧急程度排序。",
            arg("dir")
        ),
        "trace_symbol" => format!(
            "用 EveryFinder 的 search（文件名）和 grep（内容）工具定位 `{}`：分别找出定义处和引用处，给出路径、行号和上下文片段，最后说明它的作用。",
            arg("symbol")
        ),
        "disk_cleanup" => "用 EveryFinder 的 list_drives 查看各盘剩余空间，再用 list_dir / properties 统计占用最大的目录（优先 Downloads、缓存、临时目录），给出可清理清单和预计释放大小，不要直接删除，先列出来给我确认。".to_string(),
        _ => "请用 EveryFinder 的工具完成任务，并在回答里给出具体文件路径。".to_string(),
    };
    json!({
        "description": name,
        "messages": [{ "role": "user", "content": { "type": "text", "text": text } }]
    })
}

fn call_tool(params: Option<&Value>) -> Value {
    let Some(params) = params else {
        return json!({ "content": [{"type":"text","text":"缺少工具参数"}], "isError": true });
    };
    let name = params.get("name").and_then(Value::as_str).unwrap_or("");
    let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
    // fs_action 只是把通用 CRUD 收进一个工具，实际还是走原来的 API 方法
    let (method, args) = if name == "fs_action" {
        let action = args.get("action").and_then(Value::as_str).unwrap_or("").to_string();
        let mut inner = args;
        if let Some(obj) = inner.as_object_mut() { obj.remove("action"); }
        (action, inner)
    } else {
        (name.to_string(), args)
    };
    match api::call(&method, args) {
        Ok(data) => {
            let text = serde_json::to_string_pretty(&data).unwrap_or_else(|_| data.to_string());
            json!({ "content": [{ "type": "text", "text": text }] })
        }
        Err(e) => json!({ "content": [{ "type": "text", "text": e }], "isError": true }),
    }
}

pub fn run() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        if line.trim().is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let id = req.get("id").cloned().unwrap_or(Value::Null);
        let method = req.get("method").and_then(Value::as_str).unwrap_or("");
        if method.starts_with("notifications/") {
            continue; // 通知不需要响应
        }
        let result = match method {
            "initialize" => json!({
                "protocolVersion": "2024-11-05",
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "EveryFinder", "version": "0.1.0" }
            }),
            "tools/list" => json!({ "tools": tools() }),
            "tools/call" => call_tool(req.get("params")),
            "resources/list" => json!({ "resources": resources() }),
            "resources/read" => read_resource(req.get("params")),
            "prompts/list" => json!({ "prompts": prompts() }),
            "prompts/get" => get_prompt(req.get("params")),
            "ping" => json!({}),
            _ => {
                let resp = json!({
                    "jsonrpc": "2.0", "id": id,
                    "error": { "code": -32601, "message": format!("未知方法：{method}") }
                });
                let _ = writeln!(out, "{}", resp);
                let _ = out.flush();
                continue;
            }
        };
        let resp = json!({ "jsonrpc": "2.0", "id": id, "result": result });
        let _ = writeln!(out, "{}", resp);
        let _ = out.flush();
    }
}
