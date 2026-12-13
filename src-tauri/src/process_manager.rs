use crate::config::ConfigStore;
use crate::log_manager::{decode_line_bytes, LogManager};
use crate::models::{ServiceConfig, ServiceRuntimeState, ServiceSnapshot, ServiceStatus};
use crate::tray;
use crate::win_job::JobHandle;
use crate::window_hider;
use chrono::Local;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;

#[cfg(windows)]
use std::os::windows::io::AsRawHandle;
#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

/// 自动隐藏子窗口的观察窗口时长：启动后持续扫描这段时间。
const WINDOW_HIDE_DURATION_MS: u64 = 15000;
/// 观察窗口内的扫描间隔。
const WINDOW_HIDE_SCAN_INTERVAL_MS: u64 = 600;

struct RunningInstance {
    pid: u32,
    job: Arc<JobHandle>,
    stopping: Arc<AtomicBool>,
}

pub struct ProcessManager {
    states: Mutex<HashMap<String, ServiceRuntimeState>>,
    running: Mutex<HashMap<String, RunningInstance>>,
    pending_restarts: Mutex<HashMap<String, Arc<AtomicBool>>>,
    config_store: Arc<ConfigStore>,
    log_manager: Arc<LogManager>,
}

impl ProcessManager {
    pub fn new(config_store: Arc<ConfigStore>, log_manager: Arc<LogManager>) -> Self {
        let mut initial_states = HashMap::new();
        for svc in &config_store.get_config().services {
            initial_states.insert(svc.id.clone(), ServiceRuntimeState::stopped(&svc.id));
        }
        Self {
            states: Mutex::new(initial_states),
            running: Mutex::new(HashMap::new()),
            pending_restarts: Mutex::new(HashMap::new()),
            config_store,
            log_manager,
        }
    }

    pub fn sync_services_from_config(&self) {
        let services = self.config_store.get_config().services;
        let mut states = self.states.lock();
        let valid_ids: std::collections::HashSet<String> =
            services.iter().map(|s| s.id.clone()).collect();
        states.retain(|id, _| valid_ids.contains(id));
        for svc in services {
            states
                .entry(svc.id.clone())
                .or_insert_with(|| ServiceRuntimeState::stopped(&svc.id));
        }
    }

    pub fn get_snapshots(&self) -> Vec<ServiceSnapshot> {
        let cfg = self.config_store.get_config();
        let states = self.states.lock();
        cfg.services
            .into_iter()
            .map(|svc| {
                let runtime = states
                    .get(&svc.id)
                    .cloned()
                    .unwrap_or_else(|| ServiceRuntimeState::stopped(&svc.id));
                ServiceSnapshot {
                    config: svc,
                    runtime,
                }
            })
            .collect()
    }

    pub fn get_running_pids(&self) -> Vec<(String, u32)> {
        self.running
            .lock()
            .iter()
            .map(|(id, inst)| (id.clone(), inst.pid))
            .collect()
    }

    pub fn has_running_services(&self) -> bool {
        !self.running.lock().is_empty()
    }

    pub fn is_running(&self, service_id: &str) -> bool {
        self.running.lock().contains_key(service_id)
    }

    pub fn start_service(self: &Arc<Self>, app: &AppHandle, service_id: &str) -> Result<(), String> {
        self.cancel_pending_restart(service_id);
        self.start_service_inner(app, service_id, 0)
    }

    fn cancel_pending_restart(&self, service_id: &str) {
        if let Some(cancel_flag) = self.pending_restarts.lock().remove(service_id) {
            cancel_flag.store(true, Ordering::SeqCst);
        }
    }

    fn start_service_inner(
        self: &Arc<Self>,
        app: &AppHandle,
        service_id: &str,
        restart_count: u32,
    ) -> Result<(), String> {
        let cfg = self.config_store.get_config();
        let svc = cfg
            .services
            .into_iter()
            .find(|s| s.id == service_id)
            .ok_or_else(|| format!("未找到服务: {service_id}"))?;

        if self.running.lock().contains_key(service_id) {
            return Ok(());
        }

        self.set_state(
            app,
            ServiceRuntimeState {
                service_id: svc.id.clone(),
                status: ServiceStatus::Starting,
                pid: None,
                started_at: None,
                exit_code: None,
                restart_count,
            },
        );

        let mut cmd = build_command(&svc)?;
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                let err_msg = format!("启动失败: {e}");
                self.log_manager.append_line(
                    app,
                    &svc.id,
                    &svc.name,
                    "system",
                    err_msg.clone(),
                    svc.save_log_to_file,
                );
                self.set_state(
                    app,
                    ServiceRuntimeState {
                        service_id: svc.id.clone(),
                        status: ServiceStatus::Crashed,
                        pid: None,
                        started_at: None,
                        exit_code: Some(-1),
                        restart_count,
                    },
                );
                return Err(err_msg);
            }
        };

        let pid = child.id();
        let job = Arc::new(JobHandle::new()?);

        #[cfg(windows)]
        {
            let raw_handle = child.as_raw_handle() as windows_sys::Win32::Foundation::HANDLE;
            if let Err(e) = job.assign_process(raw_handle) {
                let _ = child.kill();
                return Err(e);
            }
        }

        let stopping = Arc::new(AtomicBool::new(false));
        self.running.lock().insert(
            svc.id.clone(),
            RunningInstance {
                pid,
                job: job.clone(),
                stopping: stopping.clone(),
            },
        );

        let started_at = Local::now().to_rfc3339();
        self.set_state(
            app,
            ServiceRuntimeState {
                service_id: svc.id.clone(),
                status: ServiceStatus::Running,
                pid: Some(pid),
                started_at: Some(started_at),
                exit_code: None,
                restart_count,
            },
        );

        self.log_manager.append_line(
            app,
            &svc.id,
            &svc.name,
            "system",
            format!("进程已启动 (PID: {pid})"),
            svc.save_log_to_file,
        );

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        if let Some(out) = stdout {
            spawn_log_reader(
                app.clone(),
                self.log_manager.clone(),
                svc.clone(),
                "stdout",
                out,
            );
        }
        if let Some(err) = stderr {
            spawn_log_reader(
                app.clone(),
                self.log_manager.clone(),
                svc.clone(),
                "stderr",
                err,
            );
        }

        // 自动隐藏子窗口：短周期扫描进程树，把 `start` 弹出的新控制台窗口收掉
        if self.config_store.get_config().settings.hide_child_windows {
            spawn_window_hider(self.clone(), svc.id.clone(), pid);
        }

        spawn_exit_watcher(
            app.clone(),
            self.clone(),
            svc,
            child,
            stopping,
            restart_count,
        );

        Ok(())
    }

    pub fn stop_service(self: &Arc<Self>, app: &AppHandle, service_id: &str) -> Result<(), String> {
        self.cancel_pending_restart(service_id);
        let instance = self.running.lock().remove(service_id);
        if let Some(inst) = instance {
            inst.stopping.store(true, Ordering::SeqCst);
            inst.job.terminate_all();

            if let Some(svc) = self
                .config_store
                .get_config()
                .services
                .into_iter()
                .find(|s| s.id == service_id)
            {
                self.log_manager.append_line(
                    app,
                    &svc.id,
                    &svc.name,
                    "system",
                    "已发送停止指令，进程树已终止".to_string(),
                    svc.save_log_to_file,
                );
            }

            self.set_state(app, ServiceRuntimeState::stopped(service_id));
        }
        Ok(())
    }

    pub fn restart_service(self: &Arc<Self>, app: &AppHandle, service_id: &str) -> Result<(), String> {
        self.stop_service(app, service_id)?;
        thread::sleep(Duration::from_millis(250));
        self.start_service(app, service_id)
    }

    pub fn start_all(self: &Arc<Self>, app: &AppHandle) -> Result<(), String> {
        let cfg = self.config_store.get_config();
        let delay = cfg.settings.batch_start_delay_ms;
        let ids: Vec<String> = cfg
            .services
            .into_iter()
            .filter(|s| s.include_in_batch_start)
            .map(|s| s.id)
            .collect();

        self.start_id_list(app, ids, delay);
        Ok(())
    }

    pub fn start_group(self: &Arc<Self>, app: &AppHandle, group_name: &str) -> Result<(), String> {
        let cfg = self.config_store.get_config();
        let delay = cfg.settings.batch_start_delay_ms;
        let target = group_name.trim();
        let ids: Vec<String> = cfg
            .services
            .into_iter()
            .filter(|s| s.group.trim() == target)
            .map(|s| s.id)
            .collect();

        self.start_id_list(app, ids, delay);
        Ok(())
    }

    pub fn stop_group(self: &Arc<Self>, app: &AppHandle, group_name: &str) -> Result<(), String> {
        let cfg = self.config_store.get_config();
        let target = group_name.trim();
        let ids: Vec<String> = cfg
            .services
            .into_iter()
            .filter(|s| s.group.trim() == target)
            .map(|s| s.id)
            .collect();

        for id in ids {
            if self.is_running(&id) {
                let _ = self.stop_service(app, &id);
            }
        }
        Ok(())
    }

    fn start_id_list(self: &Arc<Self>, app: &AppHandle, ids: Vec<String>, delay: u64) {
        let pm = self.clone();
        let app_handle = app.clone();
        thread::spawn(move || {
            for (idx, id) in ids.iter().enumerate() {
                if !pm.is_running(id) {
                    let _ = pm.start_service(&app_handle, id);
                }
                if delay > 0 && idx + 1 < ids.len() {
                    thread::sleep(Duration::from_millis(delay));
                }
            }
        });
    }

    pub fn stop_all(self: &Arc<Self>, app: &AppHandle) -> Result<(), String> {
        let cancel_flags: Vec<Arc<AtomicBool>> =
            self.pending_restarts.lock().drain().map(|(_, v)| v).collect();
        for f in cancel_flags {
            f.store(true, Ordering::SeqCst);
        }
        let ids: Vec<String> = self.running.lock().keys().cloned().collect();
        for id in ids {
            let _ = self.stop_service(app, &id);
        }
        Ok(())
    }

    pub fn stop_all_sync(&self) {
        let cancel_flags: Vec<Arc<AtomicBool>> =
            self.pending_restarts.lock().drain().map(|(_, v)| v).collect();
        for f in cancel_flags {
            f.store(true, Ordering::SeqCst);
        }
        let instances: Vec<(String, RunningInstance)> = self.running.lock().drain().collect();
        for (_, inst) in instances {
            inst.stopping.store(true, Ordering::SeqCst);
            inst.job.terminate_all();
        }
    }

    fn set_state(&self, app: &AppHandle, state: ServiceRuntimeState) {
        {
            let mut states = self.states.lock();
            states.insert(state.service_id.clone(), state.clone());
        }
        let _ = app.emit("service:state", &state);
        tray::refresh_tray(app);
    }
}

/// 启动一个短周期的窗口隐藏扫描器：在观察窗口内反复枚举服务进程树
/// （包括 `start` 派生的孙子进程）新建的可见窗口并隐藏。
fn spawn_window_hider(pm: Arc<ProcessManager>, service_id: String, root_pid: u32) {
    thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_millis(WINDOW_HIDE_DURATION_MS);
        // 先稍等进程真正创建窗口
        thread::sleep(Duration::from_millis(WINDOW_HIDE_SCAN_INTERVAL_MS));
        while Instant::now() < deadline {
            // 服务被停止/重启后不再隐藏
            if !pm.is_running(&service_id) {
                break;
            }
            let tree = window_hider::collect_tree_pids(&[root_pid]);
            if !tree.is_empty() {
                window_hider::hide_windows_of(&tree);
            }
            thread::sleep(Duration::from_millis(WINDOW_HIDE_SCAN_INTERVAL_MS));
        }
    });
}

fn build_command(svc: &ServiceConfig) -> Result<Command, String> {
    let working_dir = resolve_working_dir(svc);
    let mut cmd = match svc.service_type.as_str() {
        "bat" | "cmd" => {
            let mut c = Command::new("cmd.exe");
            let full_line = if svc.args.trim().is_empty() {
                format!("\"{}\"", svc.program)
            } else {
                format!("\"{}\" {}", svc.program, svc.args.trim())
            };
            #[cfg(windows)]
            {
                c.arg("/d").arg("/c").raw_arg(format!("\"{full_line}\""));
            }
            #[cfg(not(windows))]
            {
                c.arg("/d").arg("/c").arg(full_line);
            }
            c
        }
        "ps1" => {
            let mut c = Command::new("powershell.exe");
            c.args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                &svc.program,
            ]);
            if !svc.args.trim().is_empty() {
                c.args(split_args(&svc.args));
            }
            c
        }
        "command" => {
            let mut c = Command::new("cmd.exe");
            let full_line = if svc.args.trim().is_empty() {
                svc.program.clone()
            } else {
                format!("{} {}", svc.program, svc.args.trim())
            };
            #[cfg(windows)]
            {
                c.arg("/d").arg("/c").raw_arg(full_line);
            }
            #[cfg(not(windows))]
            {
                c.arg("/d").arg("/c").arg(full_line);
            }
            c
        }
        _ => {
            let mut c = Command::new(&svc.program);
            if !svc.args.trim().is_empty() {
                c.args(split_args(&svc.args));
            }
            c
        }
    };

    if let Some(dir) = working_dir {
        if Path::new(&dir).exists() {
            cmd.current_dir(dir);
        }
    }

    cmd.env("PYTHONUNBUFFERED", "1");
    for (k, v) in &svc.env {
        if !k.trim().is_empty() {
            cmd.env(k.trim(), v);
        }
    }

    Ok(cmd)
}

fn resolve_working_dir(svc: &ServiceConfig) -> Option<String> {
    if !svc.working_dir.trim().is_empty() {
        return Some(svc.working_dir.trim().to_string());
    }
    let p = Path::new(&svc.program);
    p.parent()
        .map(|parent| parent.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
}

fn split_args(input: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    for ch in input.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            c if c.is_whitespace() && !in_quotes => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        args.push(current);
    }
    args
}

fn spawn_log_reader<R: std::io::Read + Send + 'static>(
    app: AppHandle,
    log_manager: Arc<LogManager>,
    svc: ServiceConfig,
    stream_name: &'static str,
    reader: R,
) {
    thread::spawn(move || {
        let mut buf_reader = BufReader::new(reader);
        let mut raw_line = Vec::with_capacity(512);
        loop {
            raw_line.clear();
            match buf_reader.read_until(b'\n', &mut raw_line) {
                Ok(0) => break,
                Ok(_) => {
                    let text = decode_line_bytes(&raw_line, &svc.encoding);
                    log_manager.append_line(
                        &app,
                        &svc.id,
                        &svc.name,
                        stream_name,
                        text,
                        svc.save_log_to_file,
                    );
                }
                Err(_) => break,
            }
        }
    });
}

fn spawn_exit_watcher(
    app: AppHandle,
    pm: Arc<ProcessManager>,
    svc: ServiceConfig,
    mut child: Child,
    stopping: Arc<AtomicBool>,
    restart_count: u32,
) {
    thread::spawn(move || {
        let exit_code = match child.wait() {
            Ok(status) => status.code().unwrap_or(-1),
            Err(_) => -1,
        };

        let was_stopping = stopping.load(Ordering::SeqCst);
        pm.running.lock().remove(&svc.id);

        if was_stopping {
            return;
        }

        let is_crash = exit_code != 0;
        let next_status = if is_crash {
            ServiceStatus::Crashed
        } else {
            ServiceStatus::Stopped
        };

        pm.log_manager.append_line(
            &app,
            &svc.id,
            &svc.name,
            "system",
            format!("进程已退出，退出码: {exit_code}"),
            svc.save_log_to_file,
        );

        pm.set_state(
            &app,
            ServiceRuntimeState {
                service_id: svc.id.clone(),
                status: next_status,
                pid: None,
                started_at: None,
                exit_code: Some(exit_code),
                restart_count,
            },
        );

        let latest_svc = pm
            .config_store
            .get_config()
            .services
            .into_iter()
            .find(|s| s.id == svc.id)
            .unwrap_or(svc);

        if is_crash
            && latest_svc.auto_restart.enabled
            && restart_count < latest_svc.auto_restart.max_retries
        {
            let next_try = restart_count + 1;
            let delay = latest_svc.auto_restart.delay_ms.max(500);
            pm.log_manager.append_line(
                &app,
                &latest_svc.id,
                &latest_svc.name,
                "system",
                format!(
                    "将在 {delay}ms 后自动重启（第 {next_try}/{} 次）",
                    latest_svc.auto_restart.max_retries
                ),
                latest_svc.save_log_to_file,
            );

            let cancel = Arc::new(AtomicBool::new(false));
            pm.pending_restarts
                .lock()
                .insert(latest_svc.id.clone(), cancel.clone());

            let pm_clone = pm.clone();
            let app_clone = app.clone();
            let svc_id = latest_svc.id.clone();
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(delay));
                pm_clone.pending_restarts.lock().remove(&svc_id);
                if !cancel.load(Ordering::SeqCst) && !pm_clone.is_running(&svc_id) {
                    let _ = pm_clone.start_service_inner(&app_clone, &svc_id, next_try);
                }
            });
            return;
        }

        if is_crash && pm.config_store.get_config().settings.notify_on_crash {
            let _ = app
                .notification()
                .builder()
                .title("ProcessTray 服务异常退出")
                .body(format!(
                    "「{}」已退出（退出码: {}）",
                    latest_svc.name, exit_code
                ))
                .show();
        }
    });
}
