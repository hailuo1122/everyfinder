//! 内容级检索：AI 真正需要的不是「文件名在哪」，而是「内容在哪、把那段读给我」。
//! 并行按行扫描文本，流式收集命中，带文件大小与数量上限，避免把机械盘拖死。

use crossbeam_channel::unbounded;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ContentHit {
    pub path: String,
    pub line: usize,
    pub text: String,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FileSlice {
    pub path: String,
    pub start_line: usize,
    pub end_line: usize,
    pub total_lines: usize,
    pub text: String,
    pub truncated: bool,
}

struct Task {
    dir: PathBuf,
}

#[tauri::command]
pub fn grep_command(
    q: String,
    dir: Option<String>,
    ext: Option<String>,
    max_hits: Option<usize>,
) -> Vec<ContentHit> {
    let root = dir
        .map(PathBuf::from)
        .or_else(|| std::env::var("USERPROFILE").ok().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("C:\\"));
    let cap = max_hits.unwrap_or(60);
    grep(&root, &q, ext.as_deref(), cap, cap.saturating_mul(100), 2 * 1024 * 1024)
}

#[tauri::command]
pub fn read_file_command(
    path: String,
    start: Option<usize>,
    count: Option<usize>,
) -> Result<FileSlice, String> {
    read_lines(Path::new(&path), start.unwrap_or(1), count.unwrap_or(80), 2 * 1024 * 1024)
}

/// 不区分大小写的内容搜索。max_files 限制扫描文件数，max_bytes 限制单个文件大小。
pub fn grep(
    root: &Path,
    needle: &str,
    ext_filter: Option<&str>,
    max_hits: usize,
    max_files: usize,
    max_bytes: u64,
) -> Vec<ContentHit> {
    let needle_lower = needle.to_lowercase();
    if needle_lower.is_empty() || !root.is_dir() {
        return Vec::new();
    }
    let (task_tx, task_rx) = unbounded::<Task>();
    let (hit_tx, hit_rx) = unbounded::<ContentHit>();
    let remaining = Arc::new(AtomicUsize::new(1));
    let stop = Arc::new(AtomicUsize::new(0));
    let scanned = Arc::new(AtomicUsize::new(0));
    let _ = task_tx.send(Task { dir: root.to_path_buf() });

    let mut handles = Vec::new();
    for _ in 0..8 {
        let rx = task_rx.clone();
        let tx = task_tx.clone();
        let htx = hit_tx.clone();
        let rem = Arc::clone(&remaining);
        let stop2 = Arc::clone(&stop);
        let scanned2 = Arc::clone(&scanned);
        let ext = ext_filter.map(str::to_string);
        let need = needle_lower.clone();
        handles.push(thread::spawn(move || loop {
            if stop2.load(Ordering::SeqCst) > 0 { break; }
            if scanned2.load(Ordering::SeqCst) >= max_files {
                stop2.fetch_add(1, Ordering::SeqCst);
                break;
            }
            let task = match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(t) => t,
                Err(crossbeam_channel::RecvTimeoutError::Timeout) => continue,
                Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
            };
            let mut children = Vec::new();
            if let Ok(rd) = fs::read_dir(&task.dir) {
                for item in rd.flatten() {
                    let p = item.path();
                    if p.is_dir() {
                        // 构建产物 / 依赖目录不是人想搜的内容，skip 掉还能杜绝卡死
                        let skip = p.file_name()
                            .map(|n| {
                                let s = n.to_string_lossy().to_lowercase();
                                matches!(s.as_str(), "target" | "node_modules" | ".git" | "dist" | "build" | "debug" | "release")
                            })
                            .unwrap_or(false);
                        if !skip { children.push(p); }
                        continue;
                    }
                    if scanned2.fetch_add(1, Ordering::SeqCst) >= max_files { break; }
                    if let Some(ref e) = ext {
                        let actual = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
                        if actual != *e { continue; }
                    }
                    let Ok(meta) = fs::metadata(&p) else { continue };
                    if meta.len() > max_bytes || meta.len() == 0 { continue; }
                    let Ok(bytes) = fs::read(&p) else { continue };
                    if bytes.contains(&0) { continue; } // 二进制文件跳过
                    let text = String::from_utf8_lossy(&bytes);
                    for (i, line) in text.lines().enumerate() {
                        if line.to_lowercase().contains(&need) {
                            let _ = htx.send(ContentHit {
                                path: p.to_string_lossy().into_owned(),
                                line: i + 1,
                                text: line.chars().take(300).collect(),
                            });
                            if scanned2.load(Ordering::SeqCst) > max_hits * 4 { break; }
                        }
                    }
                }
            }
            for child in children {
                rem.fetch_add(1, Ordering::SeqCst);
                let _ = tx.send(Task { dir: child });
            }
            if rem.fetch_sub(1, Ordering::SeqCst) == 1 { stop2.fetch_add(1, Ordering::SeqCst); }
        }));
    }
    drop(task_tx);
    let mut hits = Vec::new();
    let deadline = std::time::Instant::now() + Duration::from_secs(8);
    while hits.len() < max_hits && std::time::Instant::now() < deadline {
        match hit_rx.recv_timeout(Duration::from_millis(50)) {
            Ok(hit) => hits.push(hit),
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
                if scanned.load(Ordering::SeqCst) >= max_files { break; }
            }
            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
        }
    }
    stop.fetch_add(1, Ordering::SeqCst);
    for h in handles { let _ = h.join(); }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grep_and_read_lines() {
        // 直接读 crate 自身的源码，不往临时目录写文件（沙箱常常拦写）
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let hits = grep(&dir, "everyfinder", Some("toml"), 10, 200, 1024 * 1024);
        assert!(!hits.is_empty(), "应该在 Cargo.toml 里搜到 everyfinder");
        let file = dir.join("Cargo.toml");
        let slice = read_lines(&file, 2, 3, 1024 * 1024).unwrap();
        assert!(slice.text.contains("2:"));
        assert!(slice.total_lines > 3);
    }
}

/// 按行读取文件片段，返回带行号的文本，供 AI 直接引用。
pub fn read_lines(path: &Path, start: usize, count: usize, max_bytes: u64) -> Result<FileSlice, String> {
    let meta = fs::metadata(path).map_err(|e| format!("读不到文件：{e}"))?;
    let too_big = meta.len() > max_bytes;
    let bytes = if too_big {
        use std::io::Read;
        let mut f = fs::File::open(path).map_err(|e| e.to_string())?;
        let mut buf = vec![0u8; max_bytes as usize];
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        buf.truncate(n);
        buf
    } else {
        fs::read(path).map_err(|e| format!("读不到文件：{e}"))?
    };
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    let start = start.max(1);
    let from = (start - 1).min(lines.len().saturating_sub(1));
    let to = (from + count.max(1)).min(lines.len());
    let mut out = String::new();
    for i in from..to {
        out.push_str(&format!("{:>6}: {}\n", i + 1, lines[i].chars().take(500).collect::<String>()));
    }
    Ok(FileSlice {
        path: path.to_string_lossy().into_owned(),
        start_line: from + 1,
        end_line: to,
        total_lines: lines.len(),
        text: out,
        truncated: too_big || to < lines.len(),
    })
}
