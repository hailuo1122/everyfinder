use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

/// 单次目录枚举的条目上限，防止超大目录卡死前端
const LIST_CAP: usize = 5000;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListResult {
    pub entries: Vec<Entry>,
    pub truncated: bool,
}

fn to_entry(p: &Path, name: String) -> Option<Entry> {
    let meta = fs::metadata(p).ok()?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    Some(Entry {
        name,
        path: p.to_string_lossy().into_owned(),
        is_dir: meta.is_dir(),
        size: if meta.is_dir() { 0 } else { meta.len() },
        modified,
    })
}

/// Win32 单次枚举：FindFirstFileExW 一次调用就带回名称/大小/时间/属性，
/// 避免 std::fs 对每个文件再发一次 metadata 系统调用（大目录卡顿主因）。
#[cfg(windows)]
fn list_dir_fast(root: &Path) -> Option<ListResult> {
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Storage::FileSystem::{
        FindClose, FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW, FindNextFileW,
        WIN32_FIND_DATAW, FILE_ATTRIBUTE_DIRECTORY, FIND_FIRST_EX_LARGE_FETCH,
    };
    let pattern: Vec<u16> = format!("{}*", root.display())
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut data = unsafe { std::mem::zeroed::<WIN32_FIND_DATAW>() };
    let handle = unsafe {
        FindFirstFileExW(
            pattern.as_ptr(),
            FindExInfoBasic,
            &mut data as *mut WIN32_FIND_DATAW as *mut std::ffi::c_void,
            FindExSearchNameMatch,
            std::ptr::null(),
            FIND_FIRST_EX_LARGE_FETCH,
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return None;
    }
    let mut entries = Vec::new();
    let mut truncated = false;
    loop {
        let end = data.cFileName.iter().position(|&c| c == 0).unwrap_or(260);
        let name = String::from_utf16_lossy(&data.cFileName[..end]);
        if name != "." && name != ".." {
            let is_dir = data.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0;
            let size = if is_dir {
                0
            } else {
                ((data.nFileSizeHigh as u64) << 32) | data.nFileSizeLow as u64
            };
            let ticks = ((data.ftLastWriteTime.dwHighDateTime as u64) << 32)
                | data.ftLastWriteTime.dwLowDateTime as u64;
            const EPOCH: u64 = 116_444_736_000_000_000;
            let modified = ticks.saturating_sub(EPOCH) / 10_000;
            entries.push(Entry {
                path: root.join(&name).to_string_lossy().into_owned(),
                name,
                is_dir,
                size,
                modified: modified as i64,
            });
            if entries.len() >= LIST_CAP {
                truncated = true;
                break;
            }
        }
        if unsafe { FindNextFileW(handle, &mut data) } == 0 {
            break;
        }
    }
    unsafe { FindClose(handle) };
    entries.sort_by(|a, b| {
        b.is_dir.cmp(&a.is_dir).then_with(|| {
            let al = a.name.to_ascii_lowercase();
            let bl = b.name.to_ascii_lowercase();
            al.cmp(&bl)
        })
    });
    Some(ListResult { entries, truncated })
}

#[tauri::command]
pub fn list_dir(path: String) -> Result<ListResult, String> {
    let root = PathBuf::from(&path);
    if !root.is_dir() {
        return Err(format!("不是文件夹：{path}"));
    }
    #[cfg(windows)]
    if let Some(result) = list_dir_fast(&root) {
        return Ok(result);
    }
    let rd = fs::read_dir(&root).map_err(|e| format!("无法打开 {path}：{e}"))?;

    let mut entries: Vec<Entry> = Vec::new();
    let mut truncated = false;
    for item in rd {
        let Ok(item) = item else { continue };
        let name = item.file_name().to_string_lossy().into_owned();
        match to_entry(&item.path(), name) {
            Some(e) => {
                if entries.len() >= LIST_CAP {
                    truncated = true;
                    break;
                }
                entries.push(e);
            }
            None => {}
        }
    }

    // 文件夹在前，同类按名称（不区分大小写）排序
    entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(ListResult { entries, truncated })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NamedPath {
    pub name: String,
    pub path: String,
}

#[tauri::command]
pub fn user_folders() -> Vec<NamedPath> {
    let mut out = Vec::new();
    if let Ok(profile) = std::env::var("USERPROFILE") {
        for (name, sub) in [
            ("桌面", "Desktop"),
            ("下载", "Downloads"),
            ("文档", "Documents"),
            ("图片", "Pictures"),
            ("音乐", "Music"),
            ("视频", "Videos"),
        ] {
            let p = Path::new(&profile).join(sub);
            if p.is_dir() {
                out.push(NamedPath {
                    name: name.into(),
                    path: p.to_string_lossy().into_owned(),
                });
            }
        }
    }
    out
}

#[tauri::command]
pub fn open_path(path: String) -> Result<(), String> {
    open::that(&path).map_err(|e| format!("无法打开：{e}"))
}

#[tauri::command]
pub fn reveal_in_explorer(path: String) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    // CREATE_NO_WINDOW，避免闪出黑色控制台
    let status = Command::new("explorer.exe")
        .args(["/select,", &path])
        .creation_flags(0x0800_0000)
        .status()
        .map_err(|e| format!("无法打开资源管理器：{e}"))?;
    // explorer.exe 无论成败都返回非零，不作判断
    let _ = status;
    Ok(())
}

#[tauri::command]
pub fn trash_path(path: String) -> Result<(), String> {
    trash::delete(&path).map_err(|e| format!("移入回收站失败：{e}"))
}

#[tauri::command]
pub fn rename_path(from: String, to: String) -> Result<(), String> {
    let to_path = {
        let p = Path::new(&from);
        match p.parent() {
            Some(parent) => parent.join(&to),
            None => PathBuf::from(&to),
        }
    };
    fs::rename(&from, &to_path).map_err(|e| format!("重命名失败：{e}"))?;
    crate::ops::record_rename(PathBuf::from(&from), to_path);
    Ok(())
}

#[tauri::command]
pub fn create_folder(parent: String, name: String) -> Result<String, String> {
    let base = Path::new(&parent).join(&name);
    let mut candidate = base.clone();
    let mut i = 2;
    while candidate.exists() {
        candidate = Path::new(&parent).join(format!("{name} ({i})"));
        i += 1;
    }
    fs::create_dir(&candidate).map_err(|e| format!("新建文件夹失败：{e}"))?;
    Ok(candidate.to_string_lossy().into_owned())
}

fn copy_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    if src.is_dir() {
        fs::create_dir_all(dst).map_err(|e| format!("创建目录失败：{e}"))?;
        let rd = fs::read_dir(src).map_err(|e| format!("读取目录失败：{e}"))?;
        for item in rd.flatten() {
            let target = dst.join(item.file_name());
            copy_recursive(&item.path(), &target)?;
        }
    } else {
        fs::copy(src, dst).map_err(|e| format!("复制失败 {}：{e}", src.display()))?;
    }
    Ok(())
}

#[tauri::command]
pub fn copy_path(src: String, dst_dir: String) -> Result<(), String> {
    let src = PathBuf::from(&src);
    let name = src
        .file_name()
        .ok_or_else(|| format!("无效路径：{}", src.display()))?
        .to_string_lossy()
        .into_owned();
    let dst = Path::new(&dst_dir).join(name);
    if dst.exists() {
        return Err(format!("目标已存在同名项：{}", dst.display()));
    }
    copy_recursive(&src, &dst)
}

#[tauri::command]
pub fn move_path(src: String, dst_dir: String) -> Result<(), String> {
    let src = PathBuf::from(&src);
    let name = src
        .file_name()
        .ok_or_else(|| format!("无效路径：{}", src.display()))?
        .to_string_lossy()
        .into_owned();
    let dst = Path::new(&dst_dir).join(name);
    if dst.exists() {
        return Err(format!("目标已存在同名项：{}", dst.display()));
    }
    // 同卷直接改名；跨卷退化为复制 + 删除
    match fs::rename(&src, &dst) {
        Ok(_) => Ok(()),
        Err(_) => {
            copy_recursive(&src, &dst)?;
            if src.is_dir() {
                fs::remove_dir_all(&src).map_err(|e| format!("移动失败：{e}"))?;
            } else {
                fs::remove_file(&src).map_err(|e| format!("移动失败：{e}"))?;
            }
            Ok(())
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextPreview {
    pub text: String,
    pub truncated: bool,
}

/// Quick Look 用：只读取文本文件前 64KB，避免大文件卡住 UI。
/// 有 BOM 则按 UTF-8 去掉，其余按 UTF-8 容错解码（中文 Windows 的 GBK 文件会显示替换符）。
#[tauri::command]
pub fn read_text_preview(path: String, max_bytes: Option<usize>) -> Result<TextPreview, String> {
    use std::io::Read;
    let cap = max_bytes.unwrap_or(65_536).clamp(1, 262_144);
    let mut file = fs::File::open(&path).map_err(|e| format!("无法打开文件：{e}"))?;
    let mut buf = vec![0u8; cap];
    let n = file.read(&mut buf).map_err(|e| format!("读取失败：{e}"))?;
    buf.truncate(n);
    if buf.starts_with(&[0xEF, 0xBB, 0xBF]) {
        buf.drain(..3);
    }
    let len = fs::metadata(&path).map(|m| m.len()).unwrap_or(n as u64);
    Ok(TextPreview {
        text: String::from_utf8_lossy(&buf).into_owned(),
        truncated: len > n as u64,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImagePreview {
    pub data_url: String,
    pub bytes: usize,
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for c in data.chunks(3) {
        let b0 = c[0];
        let b1 = *c.get(1).unwrap_or(&0);
        let b2 = *c.get(2).unwrap_or(&0);
        out.push(T[(b0 >> 2) as usize] as char);
        out.push(T[(((b0 & 3) << 4) | (b1 >> 4)) as usize] as char);
        out.push(if c.len() > 1 { T[(((b1 & 15) << 2) | (b2 >> 6)) as usize] as char } else { '=' });
        out.push(if c.len() > 2 { T[(b2 & 63) as usize] as char } else { '=' });
    }
    out
}

/// Quick Look 图片：读成 data URL 交给前端，避免开启 asset 协议（那会引入额外依赖）。
#[tauri::command]
pub fn read_image_preview(path: String, max_bytes: Option<usize>) -> Result<ImagePreview, String> {
    let cap = max_bytes.unwrap_or(12 * 1024 * 1024);
    let meta = fs::metadata(&path).map_err(|e| format!("无法读取图片：{e}"))?;
    if meta.len() > cap as u64 {
        return Err("图片太大了，请双击用系统看图工具打开".into());
    }
    let bytes = fs::read(&path).map_err(|e| format!("无法读取图片：{e}"))?;
    let ext = Path::new(&path)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let mime = match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "tif" | "tiff" => "image/tiff",
        "svg" => "image/svg+xml",
        _ => "image/png",
    };
    Ok(ImagePreview {
        data_url: format!("data:{mime};base64,{}", base64(&bytes)),
        bytes: bytes.len(),
    })
}

fn base64_decode(s: &str) -> Option<Vec<u8>> {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut rev = [255u8; 256];
    for (i, &c) in T.iter().enumerate() {
        rev[c as usize] = i as u8;
    }
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut acc = 0u32;
    let mut bits = 0u32;
    for &c in s.as_bytes() {
        if c == b'=' { break; }
        let v = rev[c as usize];
        if v == 255 { return None; }
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1u32 << bits) - 1;
        }
    }
    Some(out)
}

/// 十六进制编辑器保存：把一段字节写回原文件
#[tauri::command]
pub fn write_hex_patch(path: String, offset: u64, data: String) -> Result<(), String> {
    use std::io::{Seek, SeekFrom, Write};
    let bytes = base64_decode(&data).ok_or_else(|| "编辑数据格式不对".to_string())?;
    if bytes.is_empty() {
        return Ok(());
    }
    let mut file = fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .map_err(|e| format!("写不了这个文件：{e}（文件可能是只读的）"))?;
    file.seek(SeekFrom::Start(offset))
        .map_err(|e| format!("定位失败：{e}"))?;
    file.write_all(&bytes).map_err(|e| format!("写入失败：{e}"))?;
    file.flush().map_err(|e| format!("保存失败：{e}"))?;
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HexPreview {
    pub data: String,
    pub offset: u64,
    pub total: u64,
}

/// 二进制预览：按需读取一段，前端渲染成十六进制转储，支持翻页。
#[tauri::command]
pub fn read_hex_preview(
    path: String,
    offset: Option<u64>,
    max_bytes: Option<usize>,
) -> Result<HexPreview, String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = fs::File::open(&path).map_err(|e| format!("无法打开文件：{e}"))?;
    let total = file.metadata().map(|m| m.len()).unwrap_or(0);
    let off = offset.unwrap_or(0).min(total);
    let cap = max_bytes.unwrap_or(65_536).clamp(1024, 262_144);
    file.seek(SeekFrom::Start(off)).map_err(|e| format!("读取失败：{e}"))?;
    let mut buf = vec![0u8; cap];
    let n = file.read(&mut buf).map_err(|e| format!("读取失败：{e}"))?;
    buf.truncate(n);
    Ok(HexPreview {
        data: base64(&buf),
        offset: off,
        total,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Props {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub created: i64,
    pub modified: i64,
    pub read_only: bool,
    pub children: Option<usize>,
}

/// 异步命令：目录项目数需要枚举整个目录，放线程池执行避免阻塞 UI
#[tauri::command]
pub async fn get_properties(path: String) -> Result<Props, String> {
    use std::os::windows::fs::MetadataExt;
    let p = PathBuf::from(&path);
    let meta = fs::metadata(&p).map_err(|e| format!("无法读取属性：{e}"))?;
    let millis = |r: std::io::Result<std::time::SystemTime>| {
        r.ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0)
    };
    let children = if meta.is_dir() {
        fs::read_dir(&p).ok().map(|rd| rd.count())
    } else {
        None
    };
    Ok(Props {
        name: p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.clone()),
        path: p.to_string_lossy().into_owned(),
        is_dir: meta.is_dir(),
        size: meta.len(),
        created: millis(meta.created()),
        modified: millis(meta.modified()),
        read_only: meta.file_attributes() & 0x1 != 0,
        children,
    })
}