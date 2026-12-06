use serde::Serialize;
use windows_sys::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetVolumeInformationW,
};

// Win32 驱动器类型标准值（windows-sys 未导出这些常量，直接定义）
const DRIVE_NO_ROOT_DIR: u32 = 1;
const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const DRIVE_REMOTE: u32 = 4;
const DRIVE_CDROM: u32 = 5;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Drive {
    pub letter: String,
    pub label: String,
    pub kind: String,
    pub ready: bool,
    pub total_bytes: u64,
    pub free_bytes: u64,
}

#[tauri::command]
pub fn list_drives() -> Vec<Drive> {
    let mut out = Vec::new();
    for letter in b'A'..=b'Z' {
        let root = format!("{}:\\", letter as char);
        let root_w: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();

        let dtype = unsafe { GetDriveTypeW(root_w.as_ptr()) };
        if dtype == DRIVE_NO_ROOT_DIR {
            continue;
        }

        let kind = match dtype {
            DRIVE_FIXED => "本地磁盘",
            DRIVE_REMOVABLE => "可移动磁盘",
            DRIVE_CDROM => "光盘",
            DRIVE_REMOTE => "网络位置",
            _ => "未知",
        };

        // 卷标与文件系统；光驱空盘时会失败，标记为未就绪
        let mut volume: [u16; 261] = [0; 261];
        let mut fs_name: [u16; 261] = [0; 261];
        let mut serial = 0u32;
        let mut max_len = 0u32;
        let mut flags = 0u32;
        let ok = unsafe {
            GetVolumeInformationW(
                root_w.as_ptr(),
                volume.as_mut_ptr(),
                volume.len() as u32,
                &mut serial,
                &mut max_len,
                &mut flags,
                fs_name.as_mut_ptr(),
                fs_name.len() as u32,
            )
        };
        let label = if ok != 0 {
            let end = volume.iter().position(|&c| c == 0).unwrap_or(volume.len());
            String::from_utf16_lossy(&volume[..end])
        } else {
            String::new()
        };

        // 容量与剩余空间（卷不可读时为 0）
        let (mut total, mut free_avail, mut free_total) = (0u64, 0u64, 0u64);
        let usage_ok = ok != 0
            && unsafe {
                GetDiskFreeSpaceExW(
                    root_w.as_ptr(),
                    &mut free_avail,
                    &mut total,
                    &mut free_total,
                ) != 0
            };

        out.push(Drive {
            letter: format!("{}:", letter as char),
            label: if label.is_empty() {
                format!("本地磁盘 ({})", letter as char)
            } else {
                label
            },
            kind: kind.into(),
            ready: ok != 0,
            total_bytes: if usage_ok { total } else { 0 },
            free_bytes: if usage_ok { free_avail } else { 0 },
        });
    }
    out
}

/// 所有可访问的本地固定磁盘根路径（索引扫描的目标卷）
pub fn fixed_roots() -> Vec<String> {
    let mut out = Vec::new();
    for letter in b'A'..=b'Z' {
        let root = format!("{}:\\", letter as char);
        let root_w: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
        let t = unsafe { GetDriveTypeW(root_w.as_ptr()) };
        if t == DRIVE_FIXED && std::path::Path::new(&root).is_dir() {
            out.push(root);
        }
    }
    out
}