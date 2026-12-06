//! 批量文件操作：进度事件、同名冲突策略、最近一次操作的撤销。
//! 同步命令跑在 Tauri 的阻塞线程池，不占住 UI。

use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::Emitter;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub current: u64,
    pub total: u64,
    pub percent: u8,
    pub name: String,
    pub done: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferResult {
    pub ok: usize,
    pub skipped: usize,
    pub failed: Vec<String>,
}

/// "keep-both" = 自动改名保留两份；"replace" = 覆盖；"skip" = 跳过
fn resolve_target(dst: &Path, strategy: &str) -> Option<PathBuf> {
    if !dst.exists() {
        return Some(dst.to_path_buf());
    }
    match strategy {
        "skip" => None,
        "replace" => {
            let r = if dst.is_dir() {
                fs::remove_dir_all(dst)
            } else {
                fs::remove_file(dst)
            };
            if r.is_err() {
                None
            } else {
                Some(dst.to_path_buf())
            }
        }
        _ => {
            let name = dst.file_name().unwrap_or_default().to_string_lossy();
            let (stem, ext) = match name.rfind('.') {
                Some(i) if i > 0 => (&name[..i], &name[i..]),
                _ => (&*name, ""),
            };
            let parent = dst.parent().unwrap_or_else(|| Path::new("."));
            for i in 2..10_000 {
                let candidate = parent.join(format!("{stem} ({i}){ext}"));
                if !candidate.exists() {
                    return Some(candidate);
                }
            }
            None
        }
    }
}

fn walk_files(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_dir() {
        if let Ok(rd) = fs::read_dir(path) {
            for item in rd.flatten() {
                walk_files(&item.path(), out);
            }
        }
    } else {
        out.push(path.to_path_buf());
    }
}

struct Copier<'a> {
    app: &'a tauri::AppHandle,
    total: u64,
    done: u64,
    last_emit: u64,
    label: String,
}

impl<'a> Copier<'a> {
    fn emit(&self, name: &str, done: bool) {
        let percent = if self.total == 0 {
            100
        } else {
            ((self.done * 100 / self.total).min(100)) as u8
        };
        let _ = self.app.emit(
            "transfer-progress",
            Progress {
                current: self.done,
                total: self.total,
                percent,
                name: name.to_string(),
                done,
            },
        );
    }

    fn add(&mut self, bytes: u64, name: &str) {
        self.done += bytes;
        if self.done.saturating_sub(self.last_emit) >= 1024 * 1024 {
            self.last_emit = self.done;
            self.emit(name, false);
        }
    }
}

fn copy_tree(src: &Path, dst: &Path, cp: &mut Copier<'_>) -> Result<(), String> {
    if src.is_dir() {
        fs::create_dir_all(dst).map_err(|e| format!("创建文件夹失败 {}：{e}", dst.display()))?;
        let rd = fs::read_dir(src).map_err(|e| format!("读取文件夹失败 {}：{e}", src.display()))?;
        for item in rd.flatten() {
            copy_tree(&item.path(), &dst.join(item.file_name()), cp)?;
        }
        return Ok(());
    }
    let mut from = fs::File::open(src).map_err(|e| format!("打不开 {}: {e}", src.display()))?;
    let mut to = fs::File::create(dst).map_err(|e| format!("写不了 {}: {e}", dst.display()))?;
    use std::io::{Read, Write};
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = from.read(&mut buf).map_err(|e| format!("读取失败：{e}"))?;
        if n == 0 {
            break;
        }
        to.write_all(&buf[..n]).map_err(|e| format!("写入失败：{e}"))?;
        let label = cp.label.clone();
        cp.add(n as u64, &label);
    }
    Ok(())
}

#[tauri::command]
pub fn check_conflicts(sources: Vec<String>, dst_dir: String) -> Vec<String> {
    let base = PathBuf::from(&dst_dir);
    sources
        .iter()
        .filter_map(|s| {
            Path::new(s)
                .file_name()
                .map(|n| base.join(n))
                .filter(|p| p.exists())
                .map(|p| p.to_string_lossy().into_owned())
        })
        .collect()
}

#[tauri::command]
pub fn transfer_batch(
    app: tauri::AppHandle,
    sources: Vec<String>,
    dst_dir: String,
    mode: String,
    strategy: Option<String>,
) -> Result<TransferResult, String> {
    let strategy = strategy.unwrap_or_else(|| "keep-both".into());
    let base = PathBuf::from(&dst_dir);
    if !base.is_dir() {
        return Err(format!("目标文件夹不存在：{dst_dir}"));
    }

    // 预扫描：拿到总字节数，进度条才有意义
    let mut files = Vec::new();
    for s in &sources {
        walk_files(Path::new(s), &mut files);
    }
    let total: u64 = files
        .iter()
        .filter_map(|p| fs::metadata(p).ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum();
    let mut cp = Copier {
        app: &app,
        total,
        done: 0,
        last_emit: 0,
        label: "准备中".into(),
    };

    let mut result = TransferResult { ok: 0, skipped: 0, failed: Vec::new() };
    let mut moved = Vec::new();
    for s in &sources {
        let src = PathBuf::from(s);
        let name = src.file_name().unwrap_or_default().to_string_lossy().into_owned();
        cp.label = name.clone();
        cp.emit(&name, false);
        let Some(dst) = resolve_target(&base.join(&name), &strategy) else {
            result.skipped += 1;
            continue;
        };
        let r = match mode.as_str() {
            "copy" => copy_tree(&src, &dst, &mut cp),
            _ => match fs::rename(&src, &dst) {
                Ok(_) => Ok(()),
                Err(_) => copy_tree(&src, &dst, &mut cp).and_then(|_| {
                    if src.is_dir() {
                        fs::remove_dir_all(&src)
                    } else {
                        fs::remove_file(&src)
                    }
                    .map_err(|e| format!("移动失败：{e}"))
                }),
            },
        };
        match r {
            Ok(_) => {
                result.ok += 1;
                if mode != "copy" {
                    moved.push((src.clone(), dst.clone()));
                }
            }
            Err(e) => result.failed.push(format!("{name}：{e}")),
        }
    }
    cp.emit("完成", true);
    if !moved.is_empty() {
        record_undo(UndoOp::Move(moved));
    }
    Ok(result)
}

/* ---------- 撤销 ---------- */

enum UndoOp {
    Rename { from: PathBuf, to: PathBuf },
    Move(Vec<(PathBuf, PathBuf)>),
}

const UNDO_MAX: usize = 50;
static UNDO: Mutex<Vec<UndoOp>> = Mutex::new(Vec::new());

pub fn record_rename(from: PathBuf, to: PathBuf) {
    push_undo(UndoOp::Rename { from, to });
}

fn record_undo(op: UndoOp) {
    push_undo(op);
}

fn push_undo(op: UndoOp) {
    if let Ok(mut stack) = UNDO.lock() {
        stack.push(op);
        if stack.len() > UNDO_MAX { stack.remove(0); }
    }
}

#[tauri::command]
pub fn undo_count() -> usize {
    UNDO.lock().map(|s| s.len()).unwrap_or(0)
}

fn move_back(from: &Path, to: &Path) -> Result<(), String> {
    if !to.exists() {
        return Err(format!("找不到「{}」，可能已被移走", to.display()));
    }
    if from.exists() {
        return Err(format!("「{}」已存在，无法放回", from.display()));
    }
    if let Some(parent) = from.parent() {
        fs::create_dir_all(parent).ok();
    }
    match fs::rename(to, from) {
        Ok(_) => Ok(()),
        Err(_) => {
            let mut files = Vec::new();
            walk_files(to, &mut files);
            for f in &files {
                let rel = f.strip_prefix(to).unwrap_or(f);
                let dst = from.join(rel);
                if let Some(p) = dst.parent() {
                    fs::create_dir_all(p).ok();
                }
                fs::copy(f, &dst).map_err(|e| format!("撤回失败：{e}"))?;
            }
            if to.is_dir() {
                fs::remove_dir_all(to)
            } else {
                fs::remove_file(to)
            }
            .map_err(|e| format!("撤回失败：{e}"))
        }
    }
}

#[tauri::command]
pub fn undo_last() -> Result<Option<String>, String> {
    let op = UNDO.lock().unwrap().pop();
    match op {
        None => Ok(None),
        Some(UndoOp::Rename { from, to }) => {
            move_back(&from, &to)?;
            Ok(Some("已撤销重命名".into()))
        }
        Some(UndoOp::Move(pairs)) => {
            let mut n = 0;
            let mut err = None;
            for (from, to) in &pairs {
                match move_back(from, to) {
                    Ok(_) => n += 1,
                    Err(e) => { err = Some(e); break; }
                }
            }
            if let Some(e) = err {
                return Err(e);
            }
            Ok(Some(format!("已撤销移动 · {n} 项")))
        }
    }
}
