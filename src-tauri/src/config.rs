use crate::models::AppConfig;
use parking_lot::RwLock;
use std::fs;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

pub struct ConfigStore {
    pub data_dir: PathBuf,
    pub config_path: PathBuf,
    pub config: RwLock<AppConfig>,
}

impl ConfigStore {
    pub fn new(app: &AppHandle) -> Result<Self, String> {
        let data_dir = resolve_data_dir(app)?;
        fs::create_dir_all(&data_dir).map_err(|e| format!("创建数据目录失败: {e}"))?;
        let config_path = data_dir.join("config.json");

        let config = if config_path.exists() {
            let content = fs::read_to_string(&config_path)
                .map_err(|e| format!("读取配置文件失败: {e}"))?;
            serde_json::from_str::<AppConfig>(&content).unwrap_or_default()
        } else {
            let default_cfg = AppConfig::default();
            let json = serde_json::to_string_pretty(&default_cfg)
                .map_err(|e| format!("序列化默认配置失败: {e}"))?;
            fs::write(&config_path, json).map_err(|e| format!("写入默认配置失败: {e}"))?;
            default_cfg
        };

        Ok(Self {
            data_dir,
            config_path,
            config: RwLock::new(config),
        })
    }

    pub fn get_config(&self) -> AppConfig {
        self.config.read().clone()
    }

    pub fn save_config(&self, new_config: AppConfig) -> Result<(), String> {
        let json = serde_json::to_string_pretty(&new_config)
            .map_err(|e| format!("序列化配置失败: {e}"))?;
        let tmp_path = self.config_path.with_extension("json.tmp");
        fs::write(&tmp_path, &json).map_err(|e| format!("写入临时配置失败: {e}"))?;
        fs::rename(&tmp_path, &self.config_path).map_err(|e| format!("替换配置文件失败: {e}"))?;
        *self.config.write() = new_config;
        Ok(())
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.data_dir.join("logs")
    }

    pub fn is_portable(&self) -> bool {
        if let Ok(exe_path) = std::env::current_exe() {
            if let Some(exe_dir) = exe_path.parent() {
                return exe_dir.join("portable.flag").exists()
                    || exe_dir.join("config.json").exists();
            }
        }
        false
    }

    pub fn export_to_path(&self, dest: &str) -> Result<(), String> {
        let json = serde_json::to_string_pretty(&self.get_config())
            .map_err(|e| format!("序列化配置失败: {e}"))?;
        fs::write(dest, json).map_err(|e| format!("导出文件失败: {e}"))
    }

    pub fn import_from_path(&self, src: &str, replace_all: bool) -> Result<AppConfig, String> {
        let content = fs::read_to_string(src).map_err(|e| format!("读取导入文件失败: {e}"))?;
        let imported = serde_json::from_str::<AppConfig>(&content)
            .map_err(|e| format!("配置文件格式无效: {e}"))?;

        let mut current = self.get_config();
        if replace_all {
            current = imported;
        } else {
            for mut svc in imported.services {
                if current.services.iter().any(|s| s.id == svc.id) || svc.id.trim().is_empty() {
                    svc.id = format!("svc_{}", &uuid::Uuid::new_v4().to_string()[..8]);
                }
                current.services.push(svc);
            }
        }
        self.save_config(current.clone())?;
        Ok(current)
    }
}

#[cfg(windows)]
pub fn is_running_as_admin() -> bool {
    use std::mem::size_of;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elevation as *mut _ as *mut _,
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        );
        CloseHandle(token);
        ok != 0 && elevation.TokenIsElevated != 0
    }
}

#[cfg(not(windows))]
pub fn is_running_as_admin() -> bool {
    false
}

#[cfg(windows)]
pub fn launch_elevated_instance() -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    let exe = std::env::current_exe().map_err(|e| format!("获取当前程序路径失败: {e}"))?;
    let verb = to_wide("runas");
    let file = to_wide(&exe.to_string_lossy());
    let ret = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if (ret as usize) <= 32 {
        return Err("未能以管理员身份启动（可能被用户取消）".to_string());
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn launch_elevated_instance() -> Result<(), String> {
    Ok(())
}

fn resolve_data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            if exe_dir.join("portable.flag").exists() || exe_dir.join("config.json").exists() {
                return Ok(exe_dir.to_path_buf());
            }
        }
    }
    app.path()
        .app_data_dir()
        .map_err(|e| format!("无法获取 AppData 目录: {e}"))
}

#[cfg(windows)]
pub fn set_launch_on_boot(enabled: bool) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_SET_VALUE, REG_SZ,
    };

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    let subkey = to_wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let value_name = to_wide("ProcessTray");

    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        let status = RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_SET_VALUE, &mut hkey);
        if status != 0 {
            return Err(format!("打开注册表 Run 键失败，错误码: {status}"));
        }

        let res = if enabled {
            let exe = std::env::current_exe()
                .map_err(|e| format!("获取当前可执行文件路径失败: {e}"))?;
            let cmd = format!("\"{}\" --minimized", exe.display());
            let wide_cmd = to_wide(&cmd);
            let byte_len = (wide_cmd.len() * 2) as u32;
            let set_status = RegSetValueExW(
                hkey,
                value_name.as_ptr(),
                0,
                REG_SZ,
                wide_cmd.as_ptr() as *const u8,
                byte_len,
            );
            if set_status != 0 {
                Err(format!("写入开机自启注册表失败，错误码: {set_status}"))
            } else {
                Ok(())
            }
        } else {
            let del_status = RegDeleteValueW(hkey, value_name.as_ptr());
            if del_status != 0 && del_status != 2 {
                Err(format!("移除开机自启注册表失败，错误码: {del_status}"))
            } else {
                Ok(())
            }
        };

        RegCloseKey(hkey);
        res
    }
}

#[cfg(not(windows))]
pub fn set_launch_on_boot(_enabled: bool) -> Result<(), String> {
    Ok(())
}
