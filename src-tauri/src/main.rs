#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod admin;
mod api;
mod audit;
mod cli;
mod content;
mod drives;
mod fsx;
mod index;
mod insight;
mod mcp;
mod ops;
mod pinyin;
mod query;
mod settings;
mod stream;
mod usn;

use std::sync::{Arc, RwLock};
use tauri::{Emitter, Manager};
use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut, ShortcutState};

fn main() {
    // 同一个 exe 兼作 MCP server：AI 客户端用 `--mcp` 启动即可
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--mcp") {
        mcp::run();
        return;
    }
    if cli::run(args) {
        return;
    }
    tauri::Builder::default()
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.emit("hotkey-search", ());
                        }
                    }
                })
                .build(),
        )
        .manage(Arc::new(RwLock::new(index::SearchIndex::new())))
        .setup(|app| {
            // Windows 11：Mica 半透明窗口质感
            #[cfg(target_os = "windows")]
            {
                use tauri_plugin_global_shortcut::GlobalShortcutExt;

                if let Some(window) = app.get_webview_window("main") {
                    let _ = window_vibrancy::apply_mica(&window, None);
                }
                // 全局搜索热键：Ctrl+Space（Spotlight 式呼出）
                let _ = app
                    .global_shortcut()
                    .register(Shortcut::new(Some(Modifiers::CONTROL), Code::Space));
            }

            // 媒体流服务（Quick Look 的音视频 Range 读取）
            stream::start();
            // 读取本地设置，然后启动索引，边扫边搜
            settings::load();
            let idx = app.state::<Arc<RwLock<index::SearchIndex>>>().inner().clone();
            api::start(app.handle().clone(), Arc::clone(&idx));
            index::begin_scan(Arc::clone(&idx));
            // P2.1：USN Journal 实时监听 + 新鲜度调度器
            usn::spawn_watchers();
            index::spawn_scheduler(Arc::clone(&idx));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            admin::is_admin,
            admin::run_as_admin,
            api::api_info,
            content::grep_command,
            content::read_file_command,
            insight::outline_command,
            insight::project_scan_command,
            insight::dedupe_command,
            insight::space_command,
            audit::audit_list,
            audit::audit_clear,
            ops::undo_count,
            drives::list_drives,
            fsx::list_dir,
            fsx::user_folders,
            fsx::open_path,
            fsx::reveal_in_explorer,
            fsx::trash_path,
            fsx::rename_path,
            fsx::create_folder,
            fsx::copy_path,
            fsx::move_path,
            fsx::get_properties,
            fsx::read_text_preview,
            fsx::read_image_preview,
            fsx::read_hex_preview,
            fsx::write_hex_patch,
            stream::media_url,
            settings::get_settings,
            settings::set_settings,
            ops::check_conflicts,
            ops::transfer_batch,
            ops::undo_last,
            index::index_status,
            index::rescan,
            index::search,
        ])
        .run(tauri::generate_context!())
        .expect("EveryFinder 启动失败");
}