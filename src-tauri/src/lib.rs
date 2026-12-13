mod config;
mod log_manager;
mod metrics;
mod models;
mod process_manager;
mod tray;
mod win_job;
mod window_hider;

use config::{is_running_as_admin, launch_elevated_instance, set_launch_on_boot, ConfigStore};
use log_manager::LogManager;
use metrics::MetricsCollector;
use models::{AppConfig, AppSettings, LogEntry, ServiceConfig, ServiceSnapshot};
use process_manager::ProcessManager;
use serde::Serialize;
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    is_admin: bool,
    is_portable: bool,
    data_dir: String,
}

#[tauri::command]
fn get_app_info(store: State<'_, Arc<ConfigStore>>) -> AppInfo {
    AppInfo {
        is_admin: is_running_as_admin(),
        is_portable: store.is_portable(),
        data_dir: store.data_dir.to_string_lossy().to_string(),
    }
}

#[tauri::command]
fn restart_as_admin(app: AppHandle, pm: State<'_, Arc<ProcessManager>>) -> Result<(), String> {
    pm.stop_all_sync();
    launch_elevated_instance()?;
    app.exit(0);
    Ok(())
}

#[tauri::command]
fn get_config(store: State<'_, Arc<ConfigStore>>) -> AppConfig {
    store.get_config()
}

#[tauri::command]
fn update_settings(
    app: AppHandle,
    store: State<'_, Arc<ConfigStore>>,
    log_manager: State<'_, Arc<LogManager>>,
    settings: AppSettings,
) -> Result<AppConfig, String> {
    let mut cfg = store.get_config();
    if cfg.settings.launch_on_boot != settings.launch_on_boot {
        set_launch_on_boot(settings.launch_on_boot)?;
    }
    log_manager.update_limits(
        settings.max_log_lines_in_memory,
        settings.max_log_file_size_mb,
    );
    cfg.settings = settings;
    store.save_config(cfg.clone())?;
    tray::refresh_tray(&app);
    Ok(cfg)
}

#[tauri::command]
fn export_config(store: State<'_, Arc<ConfigStore>>, path: String) -> Result<(), String> {
    store.export_to_path(&path)
}

#[tauri::command]
fn import_config(
    app: AppHandle,
    store: State<'_, Arc<ConfigStore>>,
    pm: State<'_, Arc<ProcessManager>>,
    path: String,
    replace_all: bool,
) -> Result<AppConfig, String> {
    if replace_all {
        pm.stop_all_sync();
    }
    let cfg = store.import_from_path(&path, replace_all)?;
    pm.sync_services_from_config();
    tray::refresh_tray(&app);
    let _ = app.emit("services:updated", ());
    let _ = app.emit("config:updated", ());
    Ok(cfg)
}

#[tauri::command]
fn list_services(pm: State<'_, Arc<ProcessManager>>) -> Vec<ServiceSnapshot> {
    pm.get_snapshots()
}

#[tauri::command]
fn save_service(
    app: AppHandle,
    store: State<'_, Arc<ConfigStore>>,
    pm: State<'_, Arc<ProcessManager>>,
    mut service: ServiceConfig,
) -> Result<ServiceConfig, String> {
    if service.name.trim().is_empty() {
        return Err("服务名称不能为空".to_string());
    }
    if service.program.trim().is_empty() {
        return Err("程序路径或命令不能为空".to_string());
    }

    let mut cfg = store.get_config();
    if service.id.trim().is_empty() {
        service.id = format!("svc_{}", &Uuid::new_v4().to_string()[..8]);
        cfg.services.push(service.clone());
    } else if let Some(existing) = cfg.services.iter_mut().find(|s| s.id == service.id) {
        *existing = service.clone();
    } else {
        cfg.services.push(service.clone());
    }

    store.save_config(cfg)?;
    pm.sync_services_from_config();
    tray::refresh_tray(&app);
    let _ = app.emit("services:updated", ());
    Ok(service)
}

#[tauri::command]
fn delete_service(
    app: AppHandle,
    store: State<'_, Arc<ConfigStore>>,
    pm: State<'_, Arc<ProcessManager>>,
    service_id: String,
) -> Result<(), String> {
    if pm.is_running(&service_id) {
        pm.stop_service(&app, &service_id)?;
    }
    let mut cfg = store.get_config();
    cfg.services.retain(|s| s.id != service_id);
    store.save_config(cfg)?;
    pm.sync_services_from_config();
    tray::refresh_tray(&app);
    let _ = app.emit("services:updated", ());
    Ok(())
}

#[tauri::command]
fn reorder_services(
    app: AppHandle,
    store: State<'_, Arc<ConfigStore>>,
    ordered_ids: Vec<String>,
) -> Result<(), String> {
    let mut cfg = store.get_config();
    let mut reordered = Vec::with_capacity(cfg.services.len());
    for id in &ordered_ids {
        if let Some(pos) = cfg.services.iter().position(|s| &s.id == id) {
            reordered.push(cfg.services.remove(pos));
        }
    }
    reordered.extend(cfg.services);
    cfg.services = reordered;
    store.save_config(cfg)?;
    tray::refresh_tray(&app);
    Ok(())
}

#[tauri::command]
fn start_service(
    app: AppHandle,
    pm: State<'_, Arc<ProcessManager>>,
    service_id: String,
) -> Result<(), String> {
    pm.start_service(&app, &service_id)
}

#[tauri::command]
fn stop_service(
    app: AppHandle,
    pm: State<'_, Arc<ProcessManager>>,
    service_id: String,
) -> Result<(), String> {
    pm.stop_service(&app, &service_id)
}

#[tauri::command]
fn restart_service(
    app: AppHandle,
    pm: State<'_, Arc<ProcessManager>>,
    service_id: String,
) -> Result<(), String> {
    pm.restart_service(&app, &service_id)
}

#[tauri::command]
fn start_all_services(
    app: AppHandle,
    pm: State<'_, Arc<ProcessManager>>,
) -> Result<(), String> {
    pm.start_all(&app)
}

#[tauri::command]
fn stop_all_services(
    app: AppHandle,
    pm: State<'_, Arc<ProcessManager>>,
) -> Result<(), String> {
    pm.stop_all(&app)
}

#[tauri::command]
fn start_group_services(
    app: AppHandle,
    pm: State<'_, Arc<ProcessManager>>,
    group_name: String,
) -> Result<(), String> {
    pm.start_group(&app, &group_name)
}

#[tauri::command]
fn stop_group_services(
    app: AppHandle,
    pm: State<'_, Arc<ProcessManager>>,
    group_name: String,
) -> Result<(), String> {
    pm.stop_group(&app, &group_name)
}

#[tauri::command]
fn get_service_logs(
    log_manager: State<'_, Arc<LogManager>>,
    service_id: String,
) -> Vec<LogEntry> {
    log_manager.get_logs(&service_id)
}

#[tauri::command]
fn clear_service_logs(
    log_manager: State<'_, Arc<LogManager>>,
    service_id: String,
) {
    log_manager.clear_logs(&service_id);
}

#[tauri::command]
fn get_service_log_dir(
    store: State<'_, Arc<ConfigStore>>,
    log_manager: State<'_, Arc<LogManager>>,
    service_id: String,
) -> Result<String, String> {
    let cfg = store.get_config();
    let svc = cfg
        .services
        .into_iter()
        .find(|s| s.id == service_id)
        .ok_or_else(|| "服务不存在".to_string())?;
    let dir = log_manager.service_log_dir(&svc.name);
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建日志目录失败: {e}"))?;
    Ok(dir.to_string_lossy().to_string())
}

#[tauri::command]
fn open_folder(path: String) -> Result<(), String> {
    let p = std::path::Path::new(path.trim());
    let target = if p.is_file() {
        p.parent().unwrap_or(p)
    } else {
        p
    };
    if !target.exists() {
        return Err(format!("目录不存在: {}", target.display()));
    }
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg(target)
            .spawn()
            .map_err(|e| format!("打开文件夹失败: {e}"))?;
    }
    #[cfg(not(windows))]
    {
        let _ = target;
    }
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::show_main_window(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let handle = app.handle();
            let config_store = Arc::new(ConfigStore::new(handle).expect("初始化配置存储失败"));
            let cfg = config_store.get_config();

            let log_manager = Arc::new(LogManager::new(
                config_store.logs_dir(),
                cfg.settings.max_log_lines_in_memory,
                cfg.settings.max_log_file_size_mb,
            ));
            log_manager.cleanup_old_logs(cfg.settings.log_retention_days);

            let process_manager = Arc::new(ProcessManager::new(
                config_store.clone(),
                log_manager.clone(),
            ));

            app.manage(config_store);
            app.manage(log_manager);
            app.manage(process_manager.clone());

            tray::init_tray(handle)?;
            tray::refresh_tray(handle);

            // Background metrics & port polling (only when window is visible and services are running)
            let metrics_app = handle.clone();
            let metrics_pm = process_manager.clone();
            thread::spawn(move || {
                let mut collector = MetricsCollector::new();
                loop {
                    thread::sleep(Duration::from_secs(2));
                    let win_visible = metrics_app
                        .get_webview_window("main")
                        .and_then(|w| w.is_visible().ok())
                        .unwrap_or(false);
                    if !win_visible {
                        continue;
                    }
                    let pids = metrics_pm.get_running_pids();
                    if pids.is_empty() {
                        continue;
                    }
                    let stats = collector.collect(&pids);
                    let _ = metrics_app.emit("service:metrics", &stats);
                }
            });

            let launched_minimized = std::env::args().any(|a| a == "--minimized");
            if cfg.settings.start_minimized || launched_minimized {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.hide();
                }
            }

            if cfg.settings.auto_start_all_on_launch {
                let _ = process_manager.start_all(handle);
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                let store = app.state::<Arc<ConfigStore>>();
                if store.get_config().settings.minimize_to_tray_on_close {
                    api.prevent_close();
                    let _ = window.hide();
                } else {
                    let pm = app.state::<Arc<ProcessManager>>();
                    pm.stop_all_sync();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_app_info,
            restart_as_admin,
            get_config,
            update_settings,
            export_config,
            import_config,
            list_services,
            save_service,
            delete_service,
            reorder_services,
            start_service,
            stop_service,
            restart_service,
            start_all_services,
            stop_all_services,
            start_group_services,
            stop_group_services,
            get_service_logs,
            clear_service_logs,
            get_service_log_dir,
            open_folder,
        ])
        .run(tauri::generate_context!())
        .expect("运行 ProcessTray 失败");
}
