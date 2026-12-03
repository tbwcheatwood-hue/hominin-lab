mod ai;
mod commands;
mod db;
mod geometry;
mod morphometrics;
mod inspect;
mod models;
mod paths;
mod report;
mod security;
mod util;

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;

use serde_json::Value;
use tauri::{Manager, PhysicalPosition, PhysicalSize, Position, Size};
use tokio_util::sync::CancellationToken;

use db::Db;
use paths::AppPaths;

pub struct AppState {
    pub db: Mutex<Db>,
    pub paths: AppPaths,
    pub http: reqwest::Client,
    pub cancel: Mutex<HashMap<String, CancellationToken>>,
    pub viewer: Mutex<Value>,
    pub import_cancel: AtomicBool,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_http::init())
        .plugin(tauri_plugin_sql::Builder::default().build())
        .setup(|app| {
            let dir = app
                .path()
                .app_local_data_dir()
                .map_err(|err| std::io::Error::other(err.to_string()))?;
            let paths = AppPaths::under(dir).map_err(std::io::Error::other)?;
            let db = Db::open(&paths.database()).map_err(std::io::Error::other)?;
            db.seed(&paths).map_err(std::io::Error::other)?;
            if let Some(window) = app.get_webview_window("main") {
                if let Ok(settings) = db.settings_object() {
                    restore_window(&window, &settings);
                }
            }
            let http = reqwest::Client::builder()
                .connect_timeout(std::time::Duration::from_secs(8))
                .build()
                .map_err(|err| std::io::Error::other(err.to_string()))?;
            app.manage(AppState {
                db: Mutex::new(db),
                paths,
                http,
                cancel: Mutex::new(HashMap::new()),
                viewer: Mutex::new(serde_json::json!({})),
                import_cancel: AtomicBool::new(false),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::get_specimen,
            commands::update_specimen,
            commands::set_favorite,
            commands::set_tags,
            commands::touch_recent,
            commands::delete_specimen,
            commands::inspect_mesh,
            commands::import_specimen,
            commands::set_import_cancelled,
            commands::save_processed_mesh,
            commands::set_active_mesh,
            commands::save_thumbnail,
            commands::upsert_landmark,
            commands::delete_landmark,
            commands::create_measurement,
            commands::delete_measurement,
            commands::save_annotation,
            commands::delete_annotation,
            commands::save_comparison,
            commands::delete_comparison,
            commands::save_collection,
            commands::set_collection_member,
            commands::save_reference,
            commands::link_reference,
            commands::import_pdf,
            commands::search_references,
            commands::save_provider,
            commands::delete_provider,
            commands::test_provider,
            commands::list_models,
            commands::set_viewer_context,
            commands::list_conversations,
            commands::get_conversation,
            commands::new_conversation,
            commands::delete_conversation,
            commands::clear_conversation,
            commands::send_message,
            commands::cancel_generation,
            commands::set_setting,
            commands::backup_database,
            commands::list_backups,
            commands::restore_database,
            commands::export_specimen_json,
            commands::export_measurements_csv,
            commands::export_landmarks_csv,
            commands::export_references_csv,
            commands::export_mesh_copy,
            commands::export_report_pdf,
            commands::write_export_bytes,
            commands::align_points,
            commands::run_gpa,
            commands::run_pca,
            commands::deform_shape,
            commands::set_landmark_class,
            commands::slide_landmark,
            commands::surface_deviation,
            commands::list_analyses,
            commands::get_analysis,
            commands::list_landmark_templates,
            commands::export_analysis_json,
            commands::measure_points
        ])
        .run(tauri::generate_context!())
        .expect("Hominin Lab failed to start");
}

fn restore_window(window: &tauri::WebviewWindow, settings: &Value) {
    let Some(saved) = settings.get("window") else {
        return;
    };
    if saved.get("maximized").and_then(|value| value.as_bool()) == Some(true) {
        let _ = window.maximize();
        return;
    }
    let width = saved.get("width").and_then(|value| value.as_u64()).unwrap_or(0);
    let height = saved.get("height").and_then(|value| value.as_u64()).unwrap_or(0);
    if (900..8_000).contains(&width) && (600..5_000).contains(&height) {
        let _ = window.set_size(Size::Physical(PhysicalSize {
            width: width as u32,
            height: height as u32,
        }));
    }
    if let (Some(x), Some(y)) = (
        saved.get("x").and_then(|value| value.as_i64()),
        saved.get("y").and_then(|value| value.as_i64()),
    ) {
        let on_screen = window
            .available_monitors()
            .ok()
            .map(|monitors| {
                monitors.is_empty()
                    || monitors.iter().any(|monitor| {
                        let pos = monitor.position();
                        let size = monitor.size();
                        let min_x = pos.x as i64 - 200;
                        let max_x = pos.x as i64 + size.width as i64 - 100;
                        let min_y = pos.y as i64 - 50;
                        let max_y = pos.y as i64 + size.height as i64 - 100;
                        x >= min_x && x <= max_x && y >= min_y && y <= max_y
                    })
            })
            .unwrap_or(false);
        if on_screen && (-4_000..16_000).contains(&x) && (-4_000..16_000).contains(&y) {
            let _ = window.set_position(Position::Physical(PhysicalPosition {
                x: x as i32,
                y: y as i32,
            }));
        }
    }
}
