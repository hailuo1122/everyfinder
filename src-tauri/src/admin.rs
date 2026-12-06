//! 权限检测与「以管理员运行」重启。非管理员时索引走快照轨。

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;

#[tauri::command]
pub fn is_admin() -> bool {
    unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0 }
}

#[tauri::command]
pub fn run_as_admin() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("找不到程序位置：{e}"))?;
    let wide = |s: &OsStr| -> Vec<u16> { s.encode_wide().chain(std::iter::once(0)).collect() };
    let verb = wide(OsStr::new("runas"));
    let file = wide(exe.as_os_str());
    let ret = unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            5, // SW_SHOW
        )
    };
    if ret as isize > 32 {
        Ok(())
    } else {
        Err("系统没有同意提权——手动右键 exe 选「以管理员身份运行」也可以".into())
    }
}
