//! 枚举指定进程树内所有进程的可见顶层窗口并自动隐藏。
//!
//! 某些 `.bat` 启动脚本会用 `start "xxx" prog.exe` 派生带新控制台的
//! 子进程，这些窗口不在 `CREATE_NO_WINDOW` 的控制范围内。本模块通过
//! 周期性扫描托管的进程树，把树内进程新建的可见窗口重新隐藏掉。

#[cfg(windows)]
mod imp {
    use std::collections::HashSet;
    use std::sync::Mutex;

    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowLongW, IsWindowVisible, ShowWindowAsync, GWL_STYLE, SW_RESTORE,
        WS_CHILD,
    };

    const SW_HIDE: i32 = 0;

    static HIDDEN_STORE: Mutex<Option<HashSet<isize>>> = Mutex::new(None);

    fn get_pid_of(hwnd: HWND) -> u32 {
        let mut pid: u32 = 0;
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(
                hwnd, &mut pid,
            );
        }
        pid
    }

    fn is_relevant_window(hwnd: HWND) -> bool {
        unsafe {
            if IsWindowVisible(hwnd) == 0 {
                return false;
            }
            let style = GetWindowLongW(hwnd, GWL_STYLE);
            if style & WS_CHILD as i32 != 0 {
                return false;
            }
            true
        }
    }

    /// 隐藏 pid 集合内所有进程的可见顶层窗口。
    pub fn hide_windows_of(pids: &[u32]) {
        let pid_set: HashSet<u32> = pids.iter().copied().collect();
        let mut newly_hidden: Vec<isize> = Vec::new();

        unsafe {
            let mut data = (&pid_set, &mut newly_hidden);
            EnumWindows(Some(enum_proc), &mut data as *mut _ as LPARAM);
        }

        if !newly_hidden.is_empty() {
            let mut store = HIDDEN_STORE.lock().unwrap();
            let set = store.get_or_insert_with(HashSet::new);
            for h in newly_hidden {
                set.insert(h);
            }
        }
    }

    /// 将此前隐藏的窗口恢复显示（服务停止后通常无所谓，但保险起见提供接口）。
    pub fn restore_all_hidden() {
        let mut store = HIDDEN_STORE.lock().unwrap();
        if let Some(set) = store.take() {
            for h in set {
                let hwnd = h as HWND;
                unsafe {
                    ShowWindowAsync(hwnd, SW_RESTORE);
                }
            }
        }
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let data = &mut *(lparam as *mut (&HashSet<u32>, &mut Vec<isize>));
        let (pid_set, newly_hidden) = data;

        if !is_relevant_window(hwnd) {
            return 1;
        }

        let pid = get_pid_of(hwnd);
        if !pid_set.contains(&pid) {
            return 1;
        }

        // 已经处理过则跳过
        {
            let store = HIDDEN_STORE.lock().unwrap();
            if let Some(set) = store.as_ref() {
                if set.contains(&(hwnd as isize)) {
                    return 1;
                }
            }
        }

        unsafe {
            ShowWindowAsync(hwnd, SW_HIDE);
        }

        newly_hidden.push(hwnd as isize);
        1
    }

    /// 给定根 pid，收集整棵进程树（含自身）。复用 sysinfo 的进程快照。
    pub fn collect_tree_pids(root_pids: &[u32]) -> Vec<u32> {
        use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

        let mut sys = System::new();
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing(),
        );

        let mut children_map: std::collections::HashMap<u32, Vec<u32>> =
            std::collections::HashMap::new();
        for (pid, proc_info) in sys.processes() {
            if let Some(parent) = proc_info.parent() {
                children_map
                    .entry(parent.as_u32())
                    .or_default()
                    .push(pid.as_u32());
            }
        }

        let mut result = Vec::new();
        let mut seen = HashSet::new();
        let mut stack: Vec<u32> = root_pids.to_vec();
        while let Some(cur) = stack.pop() {
            if seen.insert(cur) {
                result.push(cur);
                if let Some(kids) = children_map.get(&cur) {
                    stack.extend(kids.iter().copied());
                }
            }
        }
        result
    }
}

#[cfg(windows)]
pub use imp::{collect_tree_pids, hide_windows_of};

#[cfg(not(windows))]
pub fn hide_windows_of(_pids: &[u32]) {}
#[cfg(not(windows))]
pub fn restore_all_hidden() {}
#[cfg(not(windows))]
pub fn collect_tree_pids(_root_pids: &[u32]) -> Vec<u32> {
    Vec::new()
}
