use std::time::{Duration, Instant};
use sysinfo::System;

pub struct Monitor {
    system: System,
    next_refresh: Instant,
}

pub struct Sample<'a> {
    pub cpu_percent: f32,
    pub cpu_name: &'a str,
    pub memory_total: u64,
    pub memory_available: u64,
    pub uptime: u64,
}

impl Monitor {
    pub fn new() -> Self {
        let mut system = System::new();
        system.refresh_cpu_all();
        system.refresh_memory();
        Self {
            system,
            next_refresh: Instant::now() + sysinfo::MINIMUM_CPU_UPDATE_INTERVAL,
        }
    }

    pub fn sample(&mut self) -> (Sample<'_>, Duration) {
        if Instant::now() >= self.next_refresh {
            self.system.refresh_cpu_usage();
            self.system.refresh_memory();
            self.next_refresh = Instant::now() + Duration::from_millis(1500);
        }
        (
            Sample {
                cpu_percent: self.system.global_cpu_usage(),
                cpu_name: self.system.cpus().first().map_or("CPU", |cpu| cpu.brand()),
                memory_total: self.system.total_memory(),
                memory_available: self.system.available_memory(),
                uptime: System::uptime(),
            },
            self.next_refresh.saturating_duration_since(Instant::now()),
        )
    }
}
