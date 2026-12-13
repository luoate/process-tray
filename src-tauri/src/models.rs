use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoRestartPolicy {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_max_retries")]
    pub max_retries: u32,
    #[serde(default = "default_restart_delay")]
    pub delay_ms: u64,
}

fn default_max_retries() -> u32 {
    3
}
fn default_restart_delay() -> u64 {
    2000
}

impl Default for AutoRestartPolicy {
    fn default() -> Self {
        Self {
            enabled: false,
            max_retries: 3,
            delay_ms: 2000,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    #[serde(default)]
    pub launch_on_boot: bool,
    #[serde(default = "default_true")]
    pub minimize_to_tray_on_close: bool,
    #[serde(default)]
    pub start_minimized: bool,
    #[serde(default)]
    pub auto_start_all_on_launch: bool,
    #[serde(default = "default_batch_delay")]
    pub batch_start_delay_ms: u64,
    #[serde(default = "default_encoding")]
    pub default_encoding: String,
    #[serde(default = "default_max_log_lines")]
    pub max_log_lines_in_memory: usize,
    #[serde(default = "default_retention_days")]
    pub log_retention_days: u32,
    #[serde(default = "default_max_log_file_mb")]
    pub max_log_file_size_mb: u32,
    #[serde(default = "default_true")]
    pub notify_on_crash: bool,
    #[serde(default = "default_true")]
    pub hide_child_windows: bool,
}

fn default_true() -> bool {
    true
}
fn default_batch_delay() -> u64 {
    300
}
fn default_encoding() -> String {
    "auto".to_string()
}
fn default_max_log_lines() -> usize {
    5000
}
fn default_retention_days() -> u32 {
    7
}
fn default_max_log_file_mb() -> u32 {
    10
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            launch_on_boot: false,
            minimize_to_tray_on_close: true,
            start_minimized: false,
            auto_start_all_on_launch: false,
            batch_start_delay_ms: 300,
            default_encoding: "auto".to_string(),
            max_log_lines_in_memory: 5000,
            log_retention_days: 7,
            max_log_file_size_mb: 10,
            notify_on_crash: true,
            hide_child_windows: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceConfig {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub group: String,
    #[serde(rename = "type")]
    pub service_type: String, // "bat" | "cmd" | "exe" | "ps1" | "command"
    pub program: String,
    #[serde(default)]
    pub args: String,
    #[serde(default)]
    pub working_dir: String,
    #[serde(default)]
    pub env: HashMap<String, String>,
    #[serde(default = "default_encoding")]
    pub encoding: String, // "auto" | "utf-8" | "gbk"
    #[serde(default = "default_true")]
    pub include_in_batch_start: bool,
    #[serde(default)]
    pub save_log_to_file: bool,
    #[serde(default)]
    pub remark: String,
    #[serde(default)]
    pub auto_restart: AutoRestartPolicy,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub settings: AppSettings,
    #[serde(default)]
    pub services: Vec<ServiceConfig>,
}

fn default_version() -> u32 {
    1
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            version: 1,
            settings: AppSettings::default(),
            services: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ServiceStatus {
    Stopped,
    Starting,
    Running,
    Crashed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceRuntimeState {
    pub service_id: String,
    pub status: ServiceStatus,
    pub pid: Option<u32>,
    pub started_at: Option<String>,
    pub exit_code: Option<i32>,
    #[serde(default)]
    pub restart_count: u32,
}

impl ServiceRuntimeState {
    pub fn stopped(service_id: &str) -> Self {
        Self {
            service_id: service_id.to_string(),
            status: ServiceStatus::Stopped,
            pid: None,
            started_at: None,
            exit_code: None,
            restart_count: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceMetrics {
    pub service_id: String,
    pub cpu_percent: f32,
    pub memory_mb: f64,
    pub ports: Vec<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub id: u64,
    pub service_id: String,
    pub timestamp: String,
    pub stream: String, // "stdout" | "stderr" | "system"
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogAppendPayload {
    pub service_id: String,
    pub entries: Vec<LogEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceSnapshot {
    pub config: ServiceConfig,
    pub runtime: ServiceRuntimeState,
}
