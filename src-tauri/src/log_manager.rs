use crate::models::{LogAppendPayload, LogEntry};
use chrono::Local;
use encoding_rs::GBK;
use parking_lot::Mutex;
use std::collections::{HashMap, VecDeque};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Emitter};

pub struct LogManager {
    buffers: Mutex<HashMap<String, VecDeque<LogEntry>>>,
    next_id: AtomicU64,
    logs_dir: PathBuf,
    max_lines: Mutex<usize>,
    max_file_bytes: Mutex<u64>,
}

impl LogManager {
    pub fn new(logs_dir: PathBuf, max_lines: usize, max_file_size_mb: u32) -> Self {
        Self {
            buffers: Mutex::new(HashMap::new()),
            next_id: AtomicU64::new(1),
            logs_dir,
            max_lines: Mutex::new(max_lines.max(200)),
            max_file_bytes: Mutex::new((max_file_size_mb.max(1) as u64) * 1024 * 1024),
        }
    }

    pub fn update_limits(&self, max_lines: usize, max_file_size_mb: u32) {
        *self.max_lines.lock() = max_lines.max(200);
        *self.max_file_bytes.lock() = (max_file_size_mb.max(1) as u64) * 1024 * 1024;
    }

    pub fn cleanup_old_logs(&self, retention_days: u32) {
        if retention_days == 0 || !self.logs_dir.exists() {
            return;
        }
        let max_age = Duration::from_secs((retention_days as u64) * 86400);
        let now = SystemTime::now();

        if let Ok(service_dirs) = fs::read_dir(&self.logs_dir) {
            for dir_entry in service_dirs.flatten() {
                let path = dir_entry.path();
                if !path.is_dir() {
                    continue;
                }
                if let Ok(files) = fs::read_dir(&path) {
                    for file_entry in files.flatten() {
                        let fpath = file_entry.path();
                        if fpath.extension().and_then(|s| s.to_str()) != Some("log") {
                            continue;
                        }
                        if let Ok(meta) = fpath.metadata() {
                            if let Ok(modified) = meta.modified() {
                                if let Ok(age) = now.duration_since(modified) {
                                    if age > max_age {
                                        let _ = fs::remove_file(&fpath);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    pub fn append_line(
        &self,
        app: &AppHandle,
        service_id: &str,
        service_name: &str,
        stream: &str,
        text: String,
        save_to_file: bool,
    ) {
        let now = Local::now();
        let entry = LogEntry {
            id: self.next_id.fetch_add(1, Ordering::Relaxed),
            service_id: service_id.to_string(),
            timestamp: now.format("%H:%M:%S").to_string(),
            stream: stream.to_string(),
            text,
        };

        if save_to_file {
            self.write_to_disk(
                service_name,
                &entry,
                &now.format("%Y-%m-%d").to_string(),
                &now.format("%H%M%S").to_string(),
            );
        }

        let max_lines = *self.max_lines.lock();
        {
            let mut map = self.buffers.lock();
            let buf = map
                .entry(service_id.to_string())
                .or_insert_with(|| VecDeque::with_capacity(512));
            if buf.len() >= max_lines {
                buf.pop_front();
            }
            buf.push_back(entry.clone());
        }

        let _ = app.emit(
            "log:append",
            LogAppendPayload {
                service_id: service_id.to_string(),
                entries: vec![entry],
            },
        );
    }

    pub fn get_logs(&self, service_id: &str) -> Vec<LogEntry> {
        let map = self.buffers.lock();
        map.get(service_id)
            .map(|buf| buf.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn clear_logs(&self, service_id: &str) {
        let mut map = self.buffers.lock();
        if let Some(buf) = map.get_mut(service_id) {
            buf.clear();
        }
    }

    pub fn service_log_dir(&self, service_name: &str) -> PathBuf {
        self.logs_dir.join(sanitize_name(service_name))
    }

    fn write_to_disk(&self, service_name: &str, entry: &LogEntry, date_str: &str, time_str: &str) {
        let dir = self.service_log_dir(service_name);
        if fs::create_dir_all(&dir).is_err() {
            return;
        }
        let file_path = dir.join(format!("{date_str}.log"));
        let max_bytes = *self.max_file_bytes.lock();
        if let Ok(meta) = fs::metadata(&file_path) {
            if meta.len() >= max_bytes {
                let rotated = dir.join(format!("{date_str}.{time_str}.log"));
                let _ = fs::rename(&file_path, rotated);
            }
        }
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(file_path) {
            let tag = match entry.stream.as_str() {
                "stderr" => "ERR",
                "system" => "SYS",
                _ => "OUT",
            };
            let _ = writeln!(f, "{} [{}] {}", entry.timestamp, tag, entry.text);
        }
    }
}

pub fn decode_line_bytes(raw: &[u8], encoding_mode: &str) -> String {
    let trimmed = raw
        .strip_suffix(b"\n")
        .unwrap_or(raw)
        .strip_suffix(b"\r")
        .unwrap_or_else(|| raw.strip_suffix(b"\n").unwrap_or(raw));

    match encoding_mode {
        "utf-8" => String::from_utf8_lossy(trimmed).into_owned(),
        "gbk" => GBK.decode(trimmed).0.into_owned(),
        _ => match std::str::from_utf8(trimmed) {
            Ok(s) => s.to_string(),
            Err(_) => GBK.decode(trimmed).0.into_owned(),
        },
    }
}

fn sanitize_name(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            _ => c,
        })
        .collect();
    let trimmed = s.trim();
    if trimmed.is_empty() {
        "service".to_string()
    } else {
        trimmed.to_string()
    }
}
