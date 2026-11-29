use crate::config::{is_running_as_admin, launch_elevated_instance, set_launch_on_boot, ConfigStore};
use crate::models::ServiceStatus;
use crate::process_manager::ProcessManager;
use std::sync::Arc;
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

const ICON_IDLE: &[u8] = include_bytes!("../icons/tray-idle.png");
const ICON_RUNNING: &[u8] = include_bytes!("../icons/tray-running.png");
const ICON_ERROR: &[u8] = include_bytes!("../icons/tray-error.png");
pub const TRAY_ID: &str = "main-tray";

pub fn init_tray(app: &AppHandle) -> tauri::Result<()> {
    let icon = Image::from_bytes(ICON_IDLE)?;
    let menu = build_tray_menu(app)?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip("ProcessTray - 就绪")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            handle_menu_event(app, event.id.as_ref());
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_main_window(tray.app_handle());
            }
        })
        .build(app)?;

    Ok(())
}

pub fn refresh_tray(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };

    let pm = app.state::<Arc<ProcessManager>>();
    let snapshots = pm.get_snapshots();
    let total = snapshots.len();
    let running = snapshots
        .iter()
        .filter(|s| {
            matches!(
                s.runtime.status,
                ServiceStatus::Running | ServiceStatus::Starting
            )
        })
        .count();
    let crashed = snapshots
        .iter()
        .filter(|s| s.runtime.status == ServiceStatus::Crashed)
        .count();

    let icon_bytes = if crashed > 0 {
        ICON_ERROR
    } else if running > 0 {
        ICON_RUNNING
    } else {
        ICON_IDLE
    };

    if let Ok(img) = Image::from_bytes(icon_bytes) {
        let _ = tray.set_icon(Some(img));
    }
    let _ = tray.set_tooltip(Some(format!(
        "ProcessTray - 运行中: {running}/{total} (异常: {crashed})"
    )));

    if let Ok(menu) = build_tray_menu(app) {
        let _ = tray.set_menu(Some(menu));
    }
}

fn build_tray_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let menu = Menu::new(app)?;

    let open_item = MenuItem::with_id(app, "open_main", "打开主界面", true, None::<&str>)?;
    let start_all_item = MenuItem::with_id(app, "start_all", "▶ 一键启动全部", true, None::<&str>)?;
    let stop_all_item = MenuItem::with_id(app, "stop_all", "■ 一键停止全部", true, None::<&str>)?;

    menu.append(&open_item)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&start_all_item)?;
    menu.append(&stop_all_item)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;

    let pm = app.state::<Arc<ProcessManager>>();
    let snapshots = pm.get_snapshots();

    if snapshots.is_empty() {
        let empty = MenuItem::with_id(app, "empty", "暂无托管服务", false, None::<&str>)?;
        menu.append(&empty)?;
    } else {
        for snap in snapshots {
            let prefix = match snap.runtime.status {
                ServiceStatus::Running => "●",
                ServiceStatus::Starting => "◐",
                ServiceStatus::Crashed => "!",
                ServiceStatus::Stopped => "○",
            };
            let status_text = match snap.runtime.status {
                ServiceStatus::Running => "运行中",
                ServiceStatus::Starting => "启动中",
                ServiceStatus::Crashed => "异常",
                ServiceStatus::Stopped => "已停止",
            };
            let title = format!("{prefix} {} ({status_text})", snap.config.name);
            let sub = Submenu::new(app, title, true)?;

            let is_running = matches!(
                snap.runtime.status,
                ServiceStatus::Running | ServiceStatus::Starting
            );

            if is_running {
                let stop_i = MenuItem::with_id(
                    app,
                    format!("svc_stop:{}", snap.config.id),
                    "停止服务",
                    true,
                    None::<&str>,
                )?;
                let restart_i = MenuItem::with_id(
                    app,
                    format!("svc_restart:{}", snap.config.id),
                    "重启服务",
                    true,
                    None::<&str>,
                )?;
                sub.append(&stop_i)?;
                sub.append(&restart_i)?;
            } else {
                let start_i = MenuItem::with_id(
                    app,
                    format!("svc_start:{}", snap.config.id),
                    "启动服务",
                    true,
                    None::<&str>,
                )?;
                sub.append(&start_i)?;
            }

            let logs_i = MenuItem::with_id(
                app,
                format!("svc_logs:{}", snap.config.id),
                "查看日志",
                true,
                None::<&str>,
            )?;
            sub.append(&logs_i)?;
            menu.append(&sub)?;
        }
    }

    menu.append(&PredefinedMenuItem::separator(app)?)?;

    let cfg_store = app.state::<Arc<ConfigStore>>();
    let launch_on_boot = cfg_store.get_config().settings.launch_on_boot;
    let boot_item = CheckMenuItem::with_id(
        app,
        "toggle_boot",
        "开机自动启动",
        true,
        launch_on_boot,
        None::<&str>,
    )?;
    let quit_item = MenuItem::with_id(app, "quit_app", "退出程序", true, None::<&str>)?;

    menu.append(&boot_item)?;
    if !is_running_as_admin() {
        let admin_item = MenuItem::with_id(
            app,
            "restart_admin",
            "以管理员身份重启",
            true,
            None::<&str>,
        )?;
        menu.append(&admin_item)?;
    }
    menu.append(&quit_item)?;

    Ok(menu)
}

fn handle_menu_event(app: &AppHandle, id: &str) {
    let pm = app.state::<Arc<ProcessManager>>().inner().clone();
    let cfg_store = app.state::<Arc<ConfigStore>>().inner().clone();

    match id {
        "open_main" => show_main_window(app),
        "start_all" => {
            let _ = pm.start_all(app);
        }
        "stop_all" => {
            let _ = pm.stop_all(app);
        }
        "toggle_boot" => {
            let mut cfg = cfg_store.get_config();
            let next = !cfg.settings.launch_on_boot;
            if set_launch_on_boot(next).is_ok() {
                cfg.settings.launch_on_boot = next;
                let _ = cfg_store.save_config(cfg);
                let _ = app.emit("config:updated", ());
                refresh_tray(app);
            }
        }
        "restart_admin" => {
            if pm.has_running_services() {
                let app_clone = app.clone();
                let pm_clone = pm.clone();
                app.dialog()
                    .message("以管理员身份重启需要先停止当前运行中的服务，是否继续？")
                    .title("管理员重启确认")
                    .kind(MessageDialogKind::Warning)
                    .buttons(MessageDialogButtons::OkCancelCustom(
                        "停止并提权重启".to_string(),
                        "取消".to_string(),
                    ))
                    .show(move |confirmed| {
                        if confirmed {
                            pm_clone.stop_all_sync();
                            if launch_elevated_instance().is_ok() {
                                app_clone.exit(0);
                            }
                        }
                    });
            } else if launch_elevated_instance().is_ok() {
                app.exit(0);
            }
        }
        "quit_app" => {
            if pm.has_running_services() {
                let app_clone = app.clone();
                let pm_clone = pm.clone();
                app.dialog()
                    .message("当前仍有托管服务正在运行，确定要停止所有服务并退出 ProcessTray 吗？")
                    .title("确认退出")
                    .kind(MessageDialogKind::Warning)
                    .buttons(MessageDialogButtons::OkCancelCustom(
                        "停止并退出".to_string(),
                        "取消".to_string(),
                    ))
                    .show(move |confirmed| {
                        if confirmed {
                            pm_clone.stop_all_sync();
                            app_clone.exit(0);
                        }
                    });
            } else {
                app.exit(0);
            }
        }
        other => {
            if let Some(svc_id) = other.strip_prefix("svc_start:") {
                let _ = pm.start_service(app, svc_id);
            } else if let Some(svc_id) = other.strip_prefix("svc_stop:") {
                let _ = pm.stop_service(app, svc_id);
            } else if let Some(svc_id) = other.strip_prefix("svc_restart:") {
                let _ = pm.restart_service(app, svc_id);
            } else if let Some(svc_id) = other.strip_prefix("svc_logs:") {
                show_main_window(app);
                let _ = app.emit("tray:select-service", svc_id);
            }
        }
    }
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

pub fn toggle_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let visible = win.is_visible().unwrap_or(false);
        let minimized = win.is_minimized().unwrap_or(false);
        if visible && !minimized {
            let _ = win.hide();
        } else {
            let _ = win.show();
            let _ = win.unminimize();
            let _ = win.set_focus();
        }
    }
}
