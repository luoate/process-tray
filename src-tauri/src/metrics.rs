use crate::models::ServiceMetrics;
use std::collections::{BTreeSet, HashMap, HashSet};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

pub struct MetricsCollector {
    sys: System,
}

impl MetricsCollector {
    pub fn new() -> Self {
        Self { sys: System::new() }
    }

    pub fn collect(&mut self, running_pids: &[(String, u32)]) -> Vec<ServiceMetrics> {
        if running_pids.is_empty() {
            return Vec::new();
        }

        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_cpu().with_memory(),
        );

        // Build parent -> children map
        let mut children_map: HashMap<u32, Vec<u32>> = HashMap::new();
        for (pid, proc_info) in self.sys.processes() {
            if let Some(parent) = proc_info.parent() {
                children_map
                    .entry(parent.as_u32())
                    .or_default()
                    .push(pid.as_u32());
            }
        }

        let listener_ports = get_tcp_listener_ports_by_pid();

        running_pids
            .iter()
            .map(|(service_id, root_pid)| {
                let mut tree_pids = HashSet::new();
                let mut stack = vec![*root_pid];
                while let Some(cur) = stack.pop() {
                    if tree_pids.insert(cur) {
                        if let Some(kids) = children_map.get(&cur) {
                            stack.extend(kids.iter().copied());
                        }
                    }
                }

                let mut cpu_sum = 0.0f32;
                let mut mem_bytes = 0u64;
                let mut port_set = BTreeSet::new();

                for p in &tree_pids {
                    if let Some(proc_info) = self.sys.process(Pid::from_u32(*p)) {
                        cpu_sum += proc_info.cpu_usage();
                        mem_bytes += proc_info.memory();
                    }
                    if let Some(ports) = listener_ports.get(p) {
                        port_set.extend(ports.iter().copied());
                    }
                }

                ServiceMetrics {
                    service_id: service_id.clone(),
                    cpu_percent: (cpu_sum * 10.0).round() / 10.0,
                    memory_mb: ((mem_bytes as f64 / (1024.0 * 1024.0)) * 10.0).round() / 10.0,
                    ports: port_set.into_iter().collect(),
                }
            })
            .collect()
    }
}

#[cfg(windows)]
fn get_tcp_listener_ports_by_pid() -> HashMap<u32, Vec<u16>> {
    use windows_sys::Win32::Foundation::NO_ERROR;
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID,
        TCP_TABLE_OWNER_PID_LISTENER,
    };
    use windows_sys::Win32::Networking::WinSock::AF_INET;

    let mut map: HashMap<u32, Vec<u16>> = HashMap::new();
    let mut size: u32 = 0;

    unsafe {
        GetExtendedTcpTable(
            std::ptr::null_mut(),
            &mut size,
            0,
            AF_INET as u32,
            TCP_TABLE_OWNER_PID_LISTENER,
            0,
        );
        if size == 0 {
            return map;
        }
        let mut buffer = vec![0u8; size as usize];
        let ret = GetExtendedTcpTable(
            buffer.as_mut_ptr() as *mut _,
            &mut size,
            0,
            AF_INET as u32,
            TCP_TABLE_OWNER_PID_LISTENER,
            0,
        );
        if ret != NO_ERROR {
            return map;
        }

        let table = &*(buffer.as_ptr() as *const MIB_TCPTABLE_OWNER_PID);
        let count = table.dwNumEntries as usize;
        let rows_ptr = table.table.as_ptr();
        for i in 0..count {
            let row: &MIB_TCPROW_OWNER_PID = &*rows_ptr.add(i);
            let port = u16::from_be((row.dwLocalPort & 0xFFFF) as u16);
            map.entry(row.dwOwningPid).or_default().push(port);
        }
    }

    map
}

#[cfg(not(windows))]
fn get_tcp_listener_ports_by_pid() -> HashMap<u32, Vec<u16>> {
    HashMap::new()
}
