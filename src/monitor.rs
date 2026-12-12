use std::collections::VecDeque;
use std::time::{Duration, Instant};
use sysinfo::{Disks, Networks, ProcessesToUpdate, System};

/// How many samples the live graphs keep (about a minute and a half).
pub const HISTORY: usize = 60;
const INTERVAL: Duration = Duration::from_millis(1500);

pub struct Monitor {
    system: System,
    networks: Networks,
    disks: Disks,
    next_refresh: Instant,
    last_refresh: Instant,
    processes_wanted_until: Instant,
    pub cpu_history: VecDeque<f32>,
    pub memory_history: VecDeque<f32>,
    pub download_history: VecDeque<f32>,
    pub upload_history: VecDeque<f32>,
    pub download_rate: f64,
    pub upload_rate: f64,
}

pub struct Sample<'a> {
    pub cpu_percent: f32,
    pub cpu_name: &'a str,
    pub memory_total: u64,
    pub memory_available: u64,
    pub uptime: u64,
}

pub struct ProcessInfo {
    pub name: String,
    pub cpu_percent: f32,
    pub memory: u64,
}

pub struct DiskInfo {
    pub label: String,
    pub total: u64,
    pub available: u64,
}

pub struct Machine {
    pub os: String,
    pub host: String,
    pub cores: usize,
    pub threads: usize,
}

impl Monitor {
    pub fn new() -> Self {
        let mut system = System::new();
        system.refresh_cpu_all();
        system.refresh_memory();
        let now = Instant::now();
        Self {
            system,
            networks: Networks::new_with_refreshed_list(),
            disks: Disks::new_with_refreshed_list(),
            next_refresh: now + sysinfo::MINIMUM_CPU_UPDATE_INTERVAL,
            last_refresh: now,
            processes_wanted_until: now,
            cpu_history: VecDeque::with_capacity(HISTORY),
            memory_history: VecDeque::with_capacity(HISTORY),
            download_history: VecDeque::with_capacity(HISTORY),
            upload_history: VecDeque::with_capacity(HISTORY),
            download_rate: 0.0,
            upload_rate: 0.0,
        }
    }

    /// Refreshes the readings when they are due. Call every frame; it is cheap otherwise.
    /// Returns how long until the next refresh.
    pub fn tick(&mut self) -> Duration {
        let now = Instant::now();
        if now >= self.next_refresh {
            let elapsed = now.duration_since(self.last_refresh).as_secs_f64().max(0.1);
            self.system.refresh_cpu_usage();
            self.system.refresh_memory();
            self.networks.refresh(true);
            let (down, up) = self.networks.values().fold((0, 0), |(down, up), data| {
                (down + data.received(), up + data.transmitted())
            });
            self.download_rate = down as f64 / elapsed;
            self.upload_rate = up as f64 / elapsed;
            if now < self.processes_wanted_until {
                self.system.refresh_processes(ProcessesToUpdate::All, true);
                self.disks.refresh(true);
            }
            let memory = fraction(
                self.system
                    .total_memory()
                    .saturating_sub(self.system.available_memory()),
                self.system.total_memory(),
            );
            push(
                &mut self.cpu_history,
                self.system.global_cpu_usage() / 100.0,
            );
            push(&mut self.memory_history, memory);
            push(&mut self.download_history, self.download_rate as f32);
            push(&mut self.upload_history, self.upload_rate as f32);
            self.last_refresh = now;
            self.next_refresh = now + INTERVAL;
        }
        self.next_refresh.saturating_duration_since(now)
    }

    pub fn sample(&self) -> Sample<'_> {
        Sample {
            cpu_percent: self.system.global_cpu_usage(),
            cpu_name: self.system.cpus().first().map_or("CPU", |cpu| cpu.brand()),
            memory_total: self.system.total_memory(),
            memory_available: self.system.available_memory(),
            uptime: System::uptime(),
        }
    }

    /// Usage of each logical core, from 0 to 1.
    pub fn cores(&self) -> Vec<f32> {
        self.system
            .cpus()
            .iter()
            .map(|cpu| cpu.cpu_usage() / 100.0)
            .collect()
    }

    /// Ask for process and disk readings for the next few seconds (they cost more to read).
    pub fn want_processes(&mut self) {
        let first = Instant::now() >= self.processes_wanted_until;
        self.processes_wanted_until = Instant::now() + Duration::from_secs(4);
        if first {
            self.system.refresh_processes(ProcessesToUpdate::All, true);
            self.disks.refresh(true);
        }
    }

    /// Apps using the most memory or CPU, grouped by name (browsers run many processes).
    pub fn top_processes(&self, by_cpu: bool, limit: usize) -> Vec<ProcessInfo> {
        let threads = self.system.cpus().len().max(1) as f32;
        let own = sysinfo::get_current_pid().ok();
        let mut grouped: Vec<ProcessInfo> = Vec::new();
        for process in self.system.processes().values() {
            if Some(process.pid()) == own || process.thread_kind().is_some() {
                continue;
            }
            let name = process
                .name()
                .to_string_lossy()
                .trim_end_matches(".exe")
                .to_owned();
            if name.is_empty() || is_protected(&name) {
                continue;
            }
            let cpu = process.cpu_usage() / threads;
            match grouped
                .iter_mut()
                .find(|item| item.name.eq_ignore_ascii_case(&name))
            {
                Some(item) => {
                    item.cpu_percent += cpu;
                    item.memory += process.memory();
                }
                None => grouped.push(ProcessInfo {
                    name,
                    cpu_percent: cpu,
                    memory: process.memory(),
                }),
            }
        }
        if by_cpu {
            grouped.sort_by(|a, b| b.cpu_percent.total_cmp(&a.cpu_percent));
        } else {
            grouped.sort_by_key(|item| std::cmp::Reverse(item.memory));
        }
        grouped.truncate(limit);
        grouped
    }

    /// Ends every process with this name. Returns how many were ended.
    pub fn end_app(&mut self, name: &str) -> usize {
        if is_protected(name) {
            return 0;
        }
        let ended = self
            .system
            .processes()
            .values()
            .filter(|process| {
                process
                    .name()
                    .to_string_lossy()
                    .trim_end_matches(".exe")
                    .eq_ignore_ascii_case(name)
            })
            .filter(|process| process.kill())
            .count();
        self.system.refresh_processes(ProcessesToUpdate::All, true);
        ended
    }

    pub fn disks(&self) -> Vec<DiskInfo> {
        let mut seen = Vec::new();
        self.disks
            .list()
            .iter()
            // Tiny system and container volumes are noise next to real drives.
            .filter(|disk| disk.total_space() >= 1024 * 1024 * 1024)
            .filter(|disk| {
                let key = (disk.name().to_owned(), disk.total_space());
                let fresh = !seen.contains(&key);
                seen.push(key);
                fresh
            })
            .map(|disk| {
                let mount = disk.mount_point().to_string_lossy().into_owned();
                let name = disk.name().to_string_lossy().into_owned();
                DiskInfo {
                    label: if name.is_empty() || name == mount {
                        mount
                    } else {
                        format!("{name} ({mount})")
                    },
                    total: disk.total_space(),
                    available: disk.available_space(),
                }
            })
            .take(6)
            .collect()
    }

    pub fn machine(&self) -> Machine {
        Machine {
            os: System::long_os_version()
                .or_else(System::name)
                .unwrap_or_else(|| "Unknown system".to_owned()),
            host: System::host_name().unwrap_or_default(),
            cores: System::physical_core_count().unwrap_or(0),
            threads: self.system.cpus().len(),
        }
    }

    /// Names of network adapters that look like a VPN tunnel and are passing traffic.
    pub fn vpn_adapters(&self) -> Vec<String> {
        self.networks
            .iter()
            .filter(|(name, data)| {
                let name = name.to_lowercase();
                [
                    "wireguard",
                    "wg",
                    "tun",
                    "tap",
                    "vpn",
                    "nord",
                    "proton",
                    "mullvad",
                    "openvpn",
                ]
                .iter()
                .any(|hint| name.contains(hint))
                    && data.total_received() > 0
            })
            .map(|(name, _)| name.clone())
            .collect()
    }
}

/// Processes Umbra never offers to end, because Windows needs them.
fn is_protected(name: &str) -> bool {
    const PROTECTED: [&str; 24] = [
        "system",
        "idle",
        "registry",
        "smss",
        "csrss",
        "wininit",
        "winlogon",
        "services",
        "lsass",
        "svchost",
        "fontdrvhost",
        "dwm",
        "explorer",
        "sihost",
        "ctfmon",
        "audiodg",
        "memory compression",
        "secure system",
        "searchhost",
        "startmenuexperiencehost",
        "runtimebroker",
        "taskhostw",
        "msmpeng",
        "umbra",
    ];
    PROTECTED.iter().any(|item| item.eq_ignore_ascii_case(name))
}

fn push(history: &mut VecDeque<f32>, value: f32) {
    if history.len() == HISTORY {
        history.pop_front();
    }
    history.push_back(value);
}

fn fraction(part: u64, total: u64) -> f32 {
    if total > 0 {
        part as f32 / total as f32
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_essentials_are_protected() {
        assert!(is_protected("csrss"));
        assert!(is_protected("Explorer"));
        assert!(!is_protected("chrome"));
    }

    #[test]
    fn history_keeps_the_latest_samples() {
        let mut history = VecDeque::new();
        for value in 0..(HISTORY + 5) {
            push(&mut history, value as f32);
        }
        assert_eq!(history.len(), HISTORY);
        assert_eq!(history.front().copied(), Some(5.0));
    }
}
