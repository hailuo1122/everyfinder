//! AI 操作审计：每次 API/MCP 调用都留痕，写入 %APPDATA%\EveryFinder\audit.jsonl。
//! 让用户敢让 AI 动自己的文件——出事了能查到是谁、什么时候、改了什么。

use serde::Serialize;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub ts: u64,
    pub tool: String,
    pub args: String,
    pub ok: bool,
    pub detail: String,
}

static LOG: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
const MAX: usize = 500;

fn path() -> Option<PathBuf> {
    std::env::var("APPDATA")
        .ok()
        .map(|p| PathBuf::from(p).join("EveryFinder").join("audit.jsonl"))
}

pub fn record(tool: &str, args: &str, ok: bool, detail: &str) {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let entry = Entry {
        ts,
        tool: tool.to_string(),
        args: args.chars().take(1200).collect(),
        ok,
        detail: detail.chars().take(1200).collect(),
    };
    if let Ok(mut log) = LOG.lock() {
        log.push(entry.clone());
        if log.len() > MAX { log.remove(0); }
    }
    if let Some(p) = path() {
        if let Some(dir) = p.parent() { let _ = fs::create_dir_all(dir); }
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(p) {
            if let Ok(line) = serde_json::to_string(&entry) {
                let _ = writeln!(f, "{line}");
            }
        }
    }
}

#[tauri::command]
pub fn audit_list(limit: Option<usize>) -> Vec<Entry> {
    let log = LOG.lock().unwrap();
    let n = limit.unwrap_or(100).min(log.len());
    log[log.len() - n..].iter().rev().cloned().collect()
}

#[tauri::command]
pub fn audit_clear() -> Result<(), String> {
    LOG.lock().unwrap().clear();
    if let Some(p) = path() { fs::write(p, "").map_err(|e| format!("清空日志失败：{e}"))?; }
    Ok(())
}
