//! EveryFinder 索引引擎（P2）
//!
//! 设计：
//! - 记录采用「父目录 ID + 文件名」而非完整路径（Everything 同款思路），
//!   完整路径只在需要时由 dir_paths 表拼接，内存占用约省一半。
//! - 字符分桶（buckets / py_buckets）：名字中出现的每个字符都建倒排，
//!   查询时取各字符桶的交集，子串匹配不必全表扫描。
//! - 扫描为多线程：任务通道分发目录，16 个 worker 并行；
//!   枚举直接用 FindFirstFileExW/FindNextFileW，单次调用即取回
//!   名称/大小/时间戳/属性，零额外系统调用。
//! - 边扫边搜：扫描期间查询立即可用，结果随索引增长。
//!
//! P2.1 规划：USN Journal 实时监听（需管理员权限），届时扫描改为
//! 「快照 + 增量日志」模式，索引新鲜度从分钟级提到毫秒级。

use crate::drives;
use crate::pinyin;
use crate::query::{self, Hit};
use crate::settings;
use crate::usn;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::{Duration, Instant};
use tauri::State;

/// 索引条目上限（约 250 万条，控制内存占用在数百 MB 内）
const MAX_RECORDS: usize = 2_500_000;
/// 并行扫描 worker 数
const WORKERS: usize = 16;

#[derive(Clone, Copy, PartialEq)]
pub enum Phase {
    Idle,
    Scanning,
    Ready,
}

/// 一条索引记录：文件与文件夹统一存放
#[derive(Clone)]
pub struct Rec {
    pub parent: u32,
    pub name: String,
    /// name 的小写形式，建索引时预计算，查询时零分配
    pub lname: String,
    /// 拼音全拼与首字母（仅含汉字的文件名才有值）
    pub py_full: String,
    pub py_head: String,
    pub is_dir: bool,
    pub size: u64,
    pub mtime: i64,
}

pub struct SearchIndex {
    pub records: Vec<Rec>,
    /// 目录 ID → 完整路径（始终以分隔符结尾，如 "C:\\Users\\admin\\"）
    pub dir_paths: Vec<String>,
    /// 名字字符（Unicode 标量值）→ 含该字符的记录 ID 列表（升序）
    pub buckets: HashMap<u32, Vec<u32>>,
    /// 拼音字符 → 全拼/首字母串中含该字符的记录 ID 列表（升序）
    pub py_buckets: HashMap<u32, Vec<u32>>,
    pub phase: Phase,
    pub truncated: bool,
    pub started: Option<Instant>,
}

impl SearchIndex {
    pub fn new() -> Self {
        SearchIndex {
            records: Vec::new(),
            dir_paths: Vec::new(),
            buckets: HashMap::new(),
            py_buckets: HashMap::new(),
            phase: Phase::Idle,
            truncated: false,
            started: None,
        }
    }

    pub fn reset(&mut self) {
        self.records.clear();
        self.dir_paths.clear();
        self.buckets.clear();
        self.py_buckets.clear();
        self.truncated = false;
    }

    pub fn add_dir(&mut self, path: String) -> u32 {
        self.dir_paths.push(path);
        (self.dir_paths.len() - 1) as u32
    }

    pub fn add_rec(&mut self, r: Rec) {
        if self.records.len() >= MAX_RECORDS {
            self.truncated = true;
            return;
        }
        let id = self.records.len() as u32;
        // 按名字里出现的每个字符入桶（同一记录每字符只入一次）。
        // 用固定容量的小数组去重，避免每条记录都分配一个 HashSet——
        // 扫描两百万条时这点分配会直接拖垮索引速度。
        let mut seen: Vec<char> = Vec::with_capacity(12);
        for c in r.lname.chars() {
            if seen.contains(&c) { continue; }
            seen.push(c);
            self.buckets.entry(c as u32).or_default().push(id);
        }
        if !r.py_full.is_empty() {
            let mut seen: Vec<char> = Vec::with_capacity(12);
            for c in r.py_full.chars().chain(r.py_head.chars()) {
                if seen.contains(&c) { continue; }
                seen.push(c);
                self.py_buckets.entry(c as u32).or_default().push(id);
            }
        }
        self.records.push(r);
    }

    /// 拼接记录完整路径
    pub fn path_of(&self, r: &Rec) -> String {
        format!("{}{}", self.dir_paths[r.parent as usize], r.name)
    }
}

struct Task {
    dir_id: u32,
    path: String,
}

#[inline]
fn lowercase(s: &str) -> String {
    if s.is_ascii() { s.to_ascii_lowercase() } else { s.to_lowercase() }
}

/// 启动（或重启）索引扫描。重复调用时若已在扫描则忽略。
pub fn begin_scan(idx: Arc<RwLock<SearchIndex>>) {
    {
        let mut g = idx.write().unwrap();
        if g.phase == Phase::Scanning {
            return;
        }
        g.reset();
        g.phase = Phase::Scanning;
        g.started = Some(Instant::now());
    }
    thread::spawn(move || {
        SCAN_BUSY.store(true, Ordering::SeqCst);
        run_scan(idx);
        LAST_REFRESH_MS.store(usn::now_ms() as usize, Ordering::SeqCst);
        SCAN_BUSY.store(false, Ordering::SeqCst);
    });
}

/* ---------- 新鲜度调度器（P2.1） ---------- */

pub static SCAN_BUSY: AtomicBool = AtomicBool::new(false);
pub static LAST_REFRESH_MS: AtomicUsize = AtomicUsize::new(0);

/// 实时轨：journal 静默此时长后触发刷新
const QUIET_MS: u64 = 8_000;
/// 常驻调度线程：实时轨按活动静默触发，快照轨按固定间隔触发
pub fn spawn_scheduler(idx: Arc<RwLock<SearchIndex>>) {
    thread::spawn(move || {
        loop {
            thread::sleep(Duration::from_secs(5));
            if SCAN_BUSY.load(Ordering::SeqCst) {
                continue;
            }
            let now = usn::now_ms();
            let last_ref = LAST_REFRESH_MS.load(Ordering::SeqCst) as u64;
            let auto_ms = settings::current()
                .refresh_seconds
                .max(30)
                .saturating_mul(1000);
            let due = if usn::JOURNAL_ACTIVE.load(Ordering::SeqCst) {
                let last_act = usn::LAST_ACTIVITY_MS.load(Ordering::SeqCst) as u64;
                last_act > last_ref && now.saturating_sub(last_act) >= QUIET_MS
            } else {
                now.saturating_sub(last_ref) >= auto_ms
            };
            if due {
                refresh_index(Arc::clone(&idx));
            }
        }
    });
}

/// 后台刷新：扫入全新索引后原子交换。
/// 交换前旧索引继续服务查询，交换只是一次写锁内的指针移交，无感知。
fn refresh_index(idx: Arc<RwLock<SearchIndex>>) {
    SCAN_BUSY.store(true, Ordering::SeqCst);
    let fresh = Arc::new(RwLock::new(SearchIndex::new()));
    run_scan(Arc::clone(&fresh));
    if let Ok(fresh_arc) = Arc::try_unwrap(fresh) {
        if let Ok(mut new) = fresh_arc.into_inner() {
            let mut g = idx.write().unwrap();
            g.records = std::mem::take(&mut new.records);
            g.buckets = std::mem::take(&mut new.buckets);
            g.py_buckets = std::mem::take(&mut new.py_buckets);
            g.dir_paths = std::mem::take(&mut new.dir_paths);
            g.truncated = new.truncated;
            g.phase = Phase::Ready;
        }
    }
    LAST_REFRESH_MS.store(usn::now_ms() as usize, Ordering::SeqCst);
    SCAN_BUSY.store(false, Ordering::SeqCst);
}

fn run_scan(idx: Arc<RwLock<SearchIndex>>) {
    let cfg = settings::current();
    let roots = if cfg.scan_roots.is_empty() {
        drives::fixed_roots()
    } else {
        cfg.scan_roots.clone()
    };
    let excludes = Arc::new(cfg.excludes.iter().map(|s| s.to_lowercase()).collect::<Vec<_>>());
    let (task_tx, task_rx) = crossbeam_channel::unbounded::<Task>();
    let remaining = Arc::new(AtomicUsize::new(0));

    {
        let mut g = idx.write().unwrap();
        for root in &roots {
            let id = g.add_dir(root.clone());
            remaining.fetch_add(1, Ordering::SeqCst);
            let _ = task_tx.send(Task {
                dir_id: id,
                path: root.clone(),
            });
        }
        if remaining.load(Ordering::SeqCst) == 0 {
            g.phase = Phase::Ready;
            return;
        }
    }

    // 停止信号在所有 worker 间共享：最后一个任务完成时置位，全体退出
    let stop = Arc::new(AtomicUsize::new(0));
    let mut handles = Vec::with_capacity(WORKERS);
    for _ in 0..WORKERS {
        let idx2 = Arc::clone(&idx);
        let rx = task_rx.clone();
        let tx = task_tx.clone();
        let rem = Arc::clone(&remaining);
        let stop = Arc::clone(&stop);
        let excludes = Arc::clone(&excludes);
        handles.push(thread::spawn(move || {
            loop {
                // 停止信号：最后一个任务完成时置位，各 worker 在下一轮退出
                if stop.load(Ordering::SeqCst) > 0 {
                    break;
                }
                let task = match rx.recv_timeout(Duration::from_millis(50)) {
                    Ok(t) => t,
                    Err(crossbeam_channel::RecvTimeoutError::Timeout) => continue,
                    Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
                };
                let (children, files) = scan_dir(&task, &excludes);

                // 提交：一次加锁完成全部写入，锁外再分发子任务
                let mut new_tasks = Vec::with_capacity(children.len());
                {
                    let mut g = idx2.write().unwrap();
                    for (name, path) in &children {
                        let dir_id = g.add_dir(path.clone());
                        let (py_full, py_head) = pinyin::romanize(name);
                        g.add_rec(Rec {
                            parent: task.dir_id,
                            lname: lowercase(name),
                            py_full,
                            py_head,
                            name: name.clone(),
                            is_dir: true,
                            size: 0,
                            mtime: 0,
                        });
                        new_tasks.push((dir_id, path.clone()));
                    }
                    for f in files {
                        g.add_rec(f);
                    }
                }
                for (dir_id, path) in new_tasks {
                    rem.fetch_add(1, Ordering::SeqCst);
                    let _ = tx.send(Task { dir_id, path });
                }
                if rem.fetch_sub(1, Ordering::SeqCst) == 1 {
                    stop.fetch_add(1, Ordering::SeqCst);
                }
            }
        }));
    }

    drop(task_tx);
    for h in handles {
        let _ = h.join();
    }
    idx.write().unwrap().phase = Phase::Ready;
}

/// 扫描一个目录：返回 (子目录 [(名称, 完整路径)], 文件记录)
///
/// 性能关键：直接用 FindFirstFileExW + FindNextFileW 枚举，
/// WIN32_FIND_DATAW 一次调用即带回 名称/大小/修改时间/属性，
/// 无需任何额外的 metadata() 系统调用（std::fs::read_dir 每个文件
/// 要多付 1–2 次调用的代价，这是旧版扫描慢的主因）。
/// FindExInfoBasic 跳过 8.3 短名生成，LARGE_FETCH 加大批量取回。
fn scan_dir(task: &Task, excludes: &[String]) -> (Vec<(String, String)>, Vec<Rec>) {
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Storage::FileSystem::{
        FindClose, FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW, FindNextFileW,
        WIN32_FIND_DATAW, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
        FIND_FIRST_EX_LARGE_FETCH,
    };

    let mut children: Vec<(String, String)> = Vec::new();
    let mut files: Vec<Rec> = Vec::new();

    let pattern: Vec<u16> = format!("{}*", task.path)
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut data = unsafe { std::mem::zeroed::<WIN32_FIND_DATAW>() };

    let h = unsafe {
        FindFirstFileExW(
            pattern.as_ptr(),
            FindExInfoBasic,
            &mut data as *mut WIN32_FIND_DATAW as *mut std::ffi::c_void,
            FindExSearchNameMatch,
            std::ptr::null(),
            FIND_FIRST_EX_LARGE_FETCH,
        )
    };
    if h == INVALID_HANDLE_VALUE {
        return (children, files);
    }

    loop {
        let attrs = data.dwFileAttributes;
        // 跳过符号链接、junction、mount point（统一按重解析点属性判断）
        if attrs & FILE_ATTRIBUTE_REPARSE_POINT == 0 {
            let end = data.cFileName.iter().position(|&c| c == 0).unwrap_or(260);
            let name = String::from_utf16_lossy(&data.cFileName[..end]);
            if name == "." || name == ".." {
                // FindFirstFileExW 会把这两个伪目录也枚举出来
            } else if attrs & FILE_ATTRIBUTE_DIRECTORY != 0 {
                let child_path = format!("{}{}\\", task.path, name);
                let low = child_path.to_lowercase();
                if excludes.iter().any(|x| !x.is_empty() && low.contains(x)) {
                    // 排除目录：入口跳过，子树也不会入队
                } else {
                    children.push((name, child_path));
                }
            } else {
                let size = ((data.nFileSizeHigh as u64) << 32) | data.nFileSizeLow as u64;
                let (py_full, py_head) = pinyin::romanize(&name);
                files.push(Rec {
                    parent: task.dir_id,
                    lname: lowercase(&name),
                    py_full,
                    py_head,
                    name,
                    is_dir: false,
                    size,
                    mtime: filetime_to_unix_ms(data.ftLastWriteTime),
                });
            }
        }
        if unsafe { FindNextFileW(h, &mut data) } == 0 {
            break;
        }
    }
    unsafe { FindClose(h) };
    (children, files)
}

/// FILETIME（1601 起、100ns 粒度）→ Unix 毫秒
fn filetime_to_unix_ms(ft: windows_sys::Win32::Foundation::FILETIME) -> i64 {
    const UNIX_EPOCH_TICKS: u64 = 116_444_736_000_000_000;
    let ticks = ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64;
    (ticks.saturating_sub(UNIX_EPOCH_TICKS) / 10_000) as i64
}

/* ---------- 前端命令 ---------- */

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusInfo {
    pub phase: String,
    pub indexed: usize,
    pub dirs: usize,
    pub truncated: bool,
    pub elapsed_ms: u64,
    pub max_records: usize,
    /// "live" = USN 实时监听中；"snapshot" = 快照模式（无管理员权限）
    pub mode: String,
    pub last_refresh: u64,
    pub journal_volumes: usize,
}

#[tauri::command]
pub fn index_status(state: State<Arc<RwLock<SearchIndex>>>) -> StatusInfo {
    let g = state.read().unwrap();
    StatusInfo {
        phase: match g.phase {
            Phase::Idle => "idle",
            Phase::Scanning => "scanning",
            Phase::Ready => "ready",
        }
        .into(),
        indexed: g.records.len(),
        dirs: g.dir_paths.len(),
        truncated: g.truncated,
        elapsed_ms: g.started.map(|s| s.elapsed().as_millis() as u64).unwrap_or(0),
        max_records: MAX_RECORDS,
        mode: if usn::JOURNAL_ACTIVE.load(Ordering::SeqCst) {
            "live".into()
        } else {
            "snapshot".into()
        },
        last_refresh: LAST_REFRESH_MS.load(Ordering::SeqCst) as u64,
        journal_volumes: usn::JOURNAL_VOLUMES.load(Ordering::SeqCst),
    }
}

#[tauri::command]
pub fn rescan(state: State<Arc<RwLock<SearchIndex>>>) {
    let idx = state.inner().clone();
    begin_scan(idx);
}

#[tauri::command]
pub fn search(
    state: State<Arc<RwLock<SearchIndex>>>,
    q: String,
    limit: Option<usize>,
) -> Result<Vec<Hit>, String> {
    if q.trim().is_empty() {
        return Ok(Vec::new());
    }
    let g = state.read().map_err(|e| e.to_string())?;
    Ok(query::search(&g, &q, limit.unwrap_or(200)))
}