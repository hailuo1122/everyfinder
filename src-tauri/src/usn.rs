//! USN Journal 实时监听（P2.1）
//!
//! 双轨制：
//! - 实时轨：以管理员运行时，为每个固定卷打开 USN Journal，
//!   轮询读取变更记录。任何活动都会刷新全局活动时间戳，
//!   调度器在「静默 8 秒」后触发一次后台刷新（原子交换索引）。
//! - 快照轨：普通权限打不开 journal（读卷日志是特权操作），
//!   JOURNAL_ACTIVE 保持 false，调度器自动降级为每 5 分钟刷新。
//!
//! journal 记录里的文件名不含完整路径（父目录只有 MFT 文件引用号），
//! 因此这里只把 journal 当作「活动探测器」，真正的索引更新交给
//! 刷新引擎重建——正确性优先，且刷新引擎已足够快。

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::Ioctl::{FSCTL_QUERY_USN_JOURNAL, FSCTL_READ_USN_JOURNAL};

/// 最近一次 journal 活动（Unix 毫秒）
pub static LAST_ACTIVITY_MS: AtomicUsize = AtomicUsize::new(0);
/// 是否有卷的 journal 可读（实时轨已启用）
pub static JOURNAL_ACTIVE: AtomicBool = AtomicBool::new(false);
/// 成功打开 journal 的卷数
pub static JOURNAL_VOLUMES: AtomicUsize = AtomicUsize::new(0);

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/* ---------- Win32 USN 结构（MS 公开契约，XP 起稳定；windows-sys 未导出） ---------- */

#[repr(C)]
#[derive(Default)]
struct UsnJournalData {
    usn_journal_id: i64,
    first_usn: i64,
    next_usn: i64,
    lowest_valid_usn: i64,
    max_usn: i64,
    maximum_size: u64,
    allocation_delta: u64,
}

#[repr(C)]
#[derive(Default)]
struct UsnReadJournalData {
    bytes_to_read: u32,
    usn_bytes: u32,
    reason_mask: u32,
    return_only_on_close: u32,
    timeout: u32,
    bytes_to_wait_for: u32,
    usn_source_id: u32,
}

#[repr(C)]
#[derive(Default)]
struct UsnRecordV2 {
    record_length: u32,
    major_version: u32,
    minor_version: u32,
    file_reference_number: i64,
    parent_file_reference_number: i64,
    usn: i64,
    reason: u32,
    length: u32,
    file_attributes: u32,
    reserved: u32,
    // V3 记录在此之后多一个 8 字节 timestamp
}

const HEADER_SIZE: usize = std::mem::size_of::<UsnReadJournalData>();
const RECORD_V2_SIZE: usize = std::mem::size_of::<UsnRecordV2>();

/* ---------- journal 打开与查询 ---------- */

/// 打开卷的 USN Journal。root 形如 "C:\"
unsafe fn open_journal(root: &str) -> HANDLE {
    let vol = format!("\\\\.\\{}", &root[..2]);
    let name: Vec<u16> = vol.encode_utf16().chain(std::iter::once(0)).collect();
    CreateFileW(
        name.as_ptr(),
        GENERIC_READ,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
        std::ptr::null(),
        OPEN_EXISTING,
        FILE_FLAG_BACKUP_SEMANTICS,
        std::ptr::null_mut(),
    )
}

unsafe fn query_journal(h: HANDLE) -> Option<UsnJournalData> {
    let mut data = UsnJournalData::default();
    let mut returned = 0u32;
    let ok = DeviceIoControl(
        h,
        FSCTL_QUERY_USN_JOURNAL,
        std::ptr::null(),
        0,
        &mut data as *mut UsnJournalData as *mut std::ffi::c_void,
        std::mem::size_of::<UsnJournalData>() as u32,
        &mut returned,
        std::ptr::null_mut(),
    );
    if ok != 0 {
        Some(data)
    } else {
        None
    }
}

/// 解析记录缓冲区：只关心「有活动」，不解析路径（见模块头注释）
unsafe fn note_records(buf: &[u8]) -> bool {
    let mut off = 0usize;
    let mut any = false;
    while off + RECORD_V2_SIZE <= buf.len() {
        let rec = std::ptr::read_unaligned(buf.as_ptr().add(off) as *const UsnRecordV2);
        let len = rec.record_length as usize;
        if len < RECORD_V2_SIZE || off + len > buf.len() {
            break;
        }
        any = true;
        off += len;
    }
    if any {
        LAST_ACTIVITY_MS.store(now_ms() as usize, Ordering::SeqCst);
    }
    any
}

/* ---------- 每卷监听线程 ---------- */

fn watch_volume(root: String) {
    unsafe {
        let h = open_journal(&root);
        if h == INVALID_HANDLE_VALUE {
            return; // 无管理员权限或卷未启用 journal → 快照轨
        }
        let mut journal = match query_journal(h) {
            Some(j) => j,
            None => {
                CloseHandle(h);
                return;
            }
        };
        JOURNAL_ACTIVE.store(true, Ordering::SeqCst);
        JOURNAL_VOLUMES.fetch_add(1, Ordering::SeqCst);

        let mut buf = vec![0u8; 128 * 1024];
        loop {
            std::thread::sleep(std::time::Duration::from_millis(400));

            let mut input = UsnReadJournalData::default();
            input.bytes_to_read = buf.len() as u32;
            input.usn_bytes = buf.len() as u32;
            input.reason_mask = 0xFFFF_FFFF;

            let mut returned = 0u32;
            let ok = DeviceIoControl(
                h,
                FSCTL_READ_USN_JOURNAL,
                &input as *const UsnReadJournalData as *const std::ffi::c_void,
                HEADER_SIZE as u32,
                buf.as_mut_ptr() as *mut std::ffi::c_void,
                buf.len() as u32,
                &mut returned,
                std::ptr::null_mut(),
            );

            if ok == 0 {
                // journal 被重建或清空过：重新查询并对齐
                if let Some(j) = query_journal(h) {
                    if j.usn_journal_id != journal.usn_journal_id {
                        journal = j;
                    }
                }
                continue;
            }

            let record_bytes = (returned as usize).saturating_sub(HEADER_SIZE);
            if record_bytes > 0 {
                note_records(&buf[HEADER_SIZE..HEADER_SIZE + record_bytes]);
            }
        }
    }
}

/// 为所有固定卷启动监听线程（打不开的自动跳过）
pub fn spawn_watchers() {
    for root in crate::drives::fixed_roots() {
        std::thread::spawn(move || watch_volume(root));
    }
}