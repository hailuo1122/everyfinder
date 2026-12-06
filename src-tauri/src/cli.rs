//! CLI 入口：AI agent 不用配 MCP，直接用 shell 调就能搜文件、读内容、改字节。
//! 默认输出 JSON；带 --text 时输出人读的格式。

use crate::{api, content, fsx, insight};
use serde_json::{json, Value};
use std::path::PathBuf;

const HELP: &str = "EveryFinder CLI

用法：
  EveryFinder --search <词> [--json|--text]
  EveryFinder --grep <词> [--dir <目录>] [--ext <扩展名>] [--limit <条数>]
  EveryFinder --context <问题> [--dir <目录>] [--max-files <数量>]
  EveryFinder --read <文件> [--start <行>] [--count <行>]
  EveryFinder --outline <文件>              # 函数/类/import 结构图
  EveryFinder --project <目录>              # 项目概览：语言分布/README/入口
  EveryFinder --dedupe <目录> [--min-size <字节>]
  EveryFinder --space <目录>                # 按子目录统计空间占用
  EveryFinder --list <目录>
  EveryFinder --open <路径>
  EveryFinder --hex-read <文件> [--offset <字节>] [--max-bytes <字节>]
  EveryFinder --hex-write <文件> <offset> <base64>
  EveryFinder --status
  EveryFinder --mcp

说明：--search / --context / --status 需要 GUI 版 EveryFinder 正在运行（共享索引）；
其余命令可独立使用。默认输出 JSON。
";

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn num(args: &[String], name: &str, default: usize) -> usize {
    flag(args, name).and_then(|s| s.parse().ok()).unwrap_or(default)
}

fn emit(value: Value, text: &str, args: &[String]) {
    if args.iter().any(|a| a == "--text") {
        println!("{text}");
    } else {
        println!("{}", serde_json::to_string(&value).unwrap_or_else(|_| value.to_string()));
    }
}

fn err(msg: &str) -> ! {
    println!("{}", json!({ "ok": false, "error": msg }));
    std::process::exit(1);
}

/// 返回 true 表示这次启动已被 CLI 接管
pub fn run(args: Vec<String>) -> bool {
    let Some(cmd) = args.first().cloned() else { return false };
    if !cmd.starts_with("--") || cmd == "--mcp" { return false; }

    match cmd.as_str() {
        "--help" | "-h" => println!("{HELP}"),
        "--status" => match api::call("status", json!({})) {
            Ok(v) => emit(v.clone(), &v.to_string(), &args),
            Err(e) => err(&e),
        },
        "--search" => {
            let q = args.get(1).cloned().unwrap_or_else(|| err("缺少搜索词"));
            let limit = num(&args, "--limit", 50);
            match api::call("search", json!({ "q": q, "limit": limit })) {
                Ok(v) => emit(v.clone(), v.to_string().as_str(), &args),
                Err(_) => {
                    // GUI 没开时退化为内容检索，至少还能干活
                    let dir = PathBuf::from(std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\".into()));
                    let hits = content::grep(&dir, &q, None, limit, limit * 100, 2 * 1024 * 1024);
                    let n = hits.len();
                    emit(json!({ "fallback": "content-grep", "count": n, "hits": hits }), &format!("GUI 未运行，退化为内容检索：找到 {n} 处命中"), &args);
                }
            }
        }
        "--grep" => {
            let q = args.get(1).cloned().unwrap_or_else(|| err("缺少检索词"));
            let dir = flag(&args, "--dir").map(PathBuf::from)
                .or_else(|| std::env::current_dir().ok())
                .unwrap_or_else(|| PathBuf::from("."));
            let limit = num(&args, "--limit", 60);
            let ext = flag(&args, "--ext");
            let hits = content::grep(&dir, &q, ext.as_deref(), limit, limit * 100, 2 * 1024 * 1024);
            let n = hits.len();
            emit(json!({ "count": n, "hits": hits }), &format!("找到 {n} 处匹配"), &args);
        }
        "--context" => {
            let q = args.get(1).cloned().unwrap_or_else(|| err("缺少问题"));
            let dir = flag(&args, "--dir")
                .unwrap_or_else(|| std::env::current_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| ".".into()));
            let max_files = num(&args, "--max-files", 12);
            match api::call("context", json!({ "q": q, "dir": dir, "maxFiles": max_files })) {
                Ok(v) => emit(v.clone(), &v.to_string(), &args),
                Err(e) => err(&e),
            }
        }
        "--read" => {
            let path = args.get(1).cloned().unwrap_or_else(|| err("缺少文件路径"));
            match content::read_lines(
                &PathBuf::from(&path),
                num(&args, "--start", 1),
                num(&args, "--count", 80),
                2 * 1024 * 1024,
            ) {
                Ok(v) => emit(json!(v.clone()), &v.text, &args),
                Err(e) => err(&e),
            }
        }
        "--outline" => {
            let path = args.get(1).cloned().unwrap_or_else(|| err("缺少文件路径"));
            match insight::outline(&PathBuf::from(&path)) {
                Ok(v) => {
                    let text = v.symbols.iter().map(|s| format!("{:>5}  {:<10} {}", s.line, s.kind, s.name)).collect::<Vec<_>>().join("\n");
                    emit(json!(v), &text, &args)
                }
                Err(e) => err(&e),
            }
        }
        "--project" => {
            let dir = args.get(1).cloned().unwrap_or_else(|| err("缺少目录路径"));
            let v = insight::project_scan(&PathBuf::from(&dir), num(&args, "--max-files", 3000));
            let text = format!("{}：{} 个文件 / {} B\n语言：{}\n关键文件：{}",
                v.dir, v.file_count, v.total_bytes,
                v.languages.iter().map(|l| format!("{} {}", l.language, l.files)).collect::<Vec<_>>().join(", "),
                v.key_files.join(", "));
            emit(json!(v), &text, &args)
        }
        "--dedupe" => {
            let dir = args.get(1).cloned().unwrap_or_else(|| err("缺少目录路径"));
            let min = flag(&args, "--min-size").and_then(|s| s.parse().ok()).unwrap_or(64 * 1024);
            let v = insight::dedupe(&PathBuf::from(&dir), 3000, min);
            let text = v.iter().map(|g| format!("{} × {} — {} B  {}", g.files.len(), g.hash, g.size, g.files.join(", "))).collect::<Vec<_>>().join("\n");
            emit(json!(v), &text, &args)
        }
        "--space" => {
            let dir = args.get(1).cloned().unwrap_or_else(|| err("缺少目录路径"));
            let v = insight::space(&PathBuf::from(&dir), 3000);
            let text = v.iter().map(|d| format!("{} — {} 个文件 / {} B", d.path, d.files, d.bytes)).collect::<Vec<_>>().join("\n");
            emit(json!(v), &text, &args)
        }
        "--list" => {
            let path = args.get(1).cloned().unwrap_or_else(|| err("缺少目录路径"));
            match fsx::list_dir(path) {
                Ok(v) => {
                    let text = v.entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>().join("\n");
                    emit(json!(v), &text, &args)
                }
                Err(e) => err(&e),
            }
        }
        "--open" => {
            let path = args.get(1).cloned().unwrap_or_else(|| err("缺少路径"));
            match fsx::open_path(path) {
                Ok(_) => emit(json!({ "ok": true }), "已打开", &args),
                Err(e) => err(&e),
            }
        }
        "--hex-read" => {
            let path = args.get(1).cloned().unwrap_or_else(|| err("缺少文件路径"));
            let offset = flag(&args, "--offset").and_then(|s| s.parse().ok());
            let max = flag(&args, "--max-bytes").and_then(|s| s.parse().ok());
            match fsx::read_hex_preview(path, offset, max) {
                Ok(v) => {
                    let text = v.data.clone();
                    emit(json!(v), &text, &args)
                }
                Err(e) => err(&e),
            }
        }
        "--hex-write" => {
            let path = args.get(1).cloned().unwrap_or_else(|| err("缺少文件路径"));
            let offset = args.get(2).and_then(|s| s.parse().ok()).unwrap_or_else(|| err("缺少 offset"));
            let data = args.get(3).cloned().unwrap_or_else(|| err("缺少 base64 数据"));
            match fsx::write_hex_patch(path, offset, data) {
                Ok(_) => emit(json!({ "ok": true }), "已写回文件", &args),
                Err(e) => err(&e),
            }
        }
        _ => err(&format!("未知命令 {cmd}，用 --help 看用法")),
    }
    true
}
