//! 设置持久化：索引范围、排除规则、刷新间隔、开机自启。
//! 存到 %APPDATA%\EveryFinder\settings.json，纯本地，不联网。

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::RwLock;

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub scan_roots: Vec<String>,
    pub excludes: Vec<String>,
    pub refresh_seconds: u64,
    pub autostart: bool,
    /// 是否开放本地 API / MCP（AI 借此操控文件与编辑十六进制）
    #[serde(default = "default_true")]
    pub api_enabled: bool,
}

fn default_true() -> bool { true }

impl Default for Settings {
    fn default() -> Self {
        Settings {
            scan_roots: crate::drives::fixed_roots(),
            excludes: vec![
                "$Recycle.Bin".into(),
                "System Volume Information".into(),
                r"Windows\WinSxS".into(),
            ],
            refresh_seconds: 300,
            autostart: false,
            api_enabled: true,
        }
    }
}

static CURRENT: RwLock<Option<Settings>> = RwLock::new(None);

fn file_path() -> Option<PathBuf> {
    std::env::var("APPDATA").ok().map(|p| {
        PathBuf::from(p).join("EveryFinder").join("settings.json")
    })
}

pub fn load() -> Settings {
    let loaded = file_path()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str::<Settings>(&s).ok())
        .unwrap_or_default();
    *CURRENT.write().unwrap() = Some(loaded.clone());
    loaded
}

pub fn current() -> Settings {
    CURRENT
        .read()
        .unwrap()
        .clone()
        .unwrap_or_else(Settings::default)
}

#[tauri::command]
pub fn get_settings() -> Settings {
    current()
}

#[tauri::command]
pub fn set_settings(next: Settings) -> Result<(), String> {
    if let Some(p) = file_path() {
        if let Some(dir) = p.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("无法创建配置文件夹：{e}"))?;
        }
        let json = serde_json::to_string_pretty(&next).map_err(|e| e.to_string())?;
        fs::write(&p, json).map_err(|e| format!("无法保存设置：{e}"))?;
    }
    set_autostart(next.autostart)?;
    *CURRENT.write().unwrap() = Some(next);
    Ok(())
}

fn set_autostart(enabled: bool) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY_CURRENT_USER, HKEY,
        KEY_READ, KEY_SET_VALUE, REG_SZ,
    };
    let wide = |s: &OsStr| -> Vec<u16> { s.encode_wide().chain(std::iter::once(0)).collect() };
    let sub = wide(OsStr::new(r"Software\Microsoft\Windows\CurrentVersion\Run"));
    let name = wide(OsStr::new("EveryFinder"));
    let root: HKEY = HKEY_CURRENT_USER;
    let mut hkey: HKEY = std::ptr::null_mut();
    let r = unsafe {
        RegOpenKeyExW(root, sub.as_ptr(), 0, KEY_READ | KEY_SET_VALUE, &mut hkey)
    };
    if r != 0 {
        return Err(format!("打不开开机启动设置：错误码 {r}"));
    }
    let result = if enabled {
        let exe = std::env::current_exe().map_err(|e| format!("找不到程序位置：{e}"))?;
        let value = wide(OsStr::new(&format!("\"{}\"", exe.display())));
        unsafe {
            RegSetValueExW(
                hkey,
                name.as_ptr(),
                0,
                REG_SZ,
                value.as_ptr() as *const u8,
                (value.len() * 2) as u32,
            )
        }
    } else {
        unsafe { RegDeleteValueW(hkey, name.as_ptr()) }
    };
    unsafe { RegCloseKey(hkey) };
    if result == 0 {
        Ok(())
    } else {
        Err(format!("设置开机启动失败：错误码 {result}"))
    }
}
