use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Instant;
use sysinfo::{
    Components, CpuRefreshKind, DiskRefreshKind, Disks, Gpus, MemoryRefreshKind, Networks,
    ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StatKind {
    // Core group (shown before the divider).
    Cpu,
    Memory,
    NetDown,
    NetUp,
    // Extra group (shown after the divider).
    Disk,
    DiskIo,
    Gpu,
    Swap,
    Temp,
    Battery,
    CpuFreq,
    Processes,
    Uptime,
}

impl StatKind {
    pub const ALL: [StatKind; 13] = [
        StatKind::Cpu,
        StatKind::Memory,
        StatKind::NetDown,
        StatKind::NetUp,
        StatKind::Disk,
        StatKind::DiskIo,
        StatKind::Gpu,
        StatKind::Swap,
        StatKind::Temp,
        StatKind::Battery,
        StatKind::CpuFreq,
        StatKind::Processes,
        StatKind::Uptime,
    ];

    pub fn is_core(self) -> bool {
        matches!(
            self,
            StatKind::Cpu | StatKind::Memory | StatKind::NetDown | StatKind::NetUp
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            StatKind::Cpu => "CPU",
            StatKind::Memory => "RAM",
            StatKind::NetDown => "Down",
            StatKind::NetUp => "Up",
            StatKind::Disk => "Disk",
            StatKind::DiskIo => "Disk IO",
            StatKind::Gpu => "GPU",
            StatKind::Swap => "Swap",
            StatKind::Temp => "Temp",
            StatKind::Battery => "Bat",
            StatKind::CpuFreq => "Clock",
            StatKind::Processes => "Proc",
            StatKind::Uptime => "Uptime",
        }
    }

    /// Logical group index (0=compute, 1=throughput, 2=system) for vertical dividers.
    pub fn dock_group(self) -> u8 {
        match self {
            StatKind::Cpu | StatKind::Memory | StatKind::Gpu | StatKind::Swap => 0,
            StatKind::NetDown | StatKind::NetUp | StatKind::DiskIo => 1,
            StatKind::Disk
            | StatKind::Temp
            | StatKind::Battery
            | StatKind::CpuFreq
            | StatKind::Processes
            | StatKind::Uptime => 2,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            StatKind::Cpu => "CPU Usage",
            StatKind::Memory => "Memory Usage",
            StatKind::NetDown => "Download Speed",
            StatKind::NetUp => "Upload Speed",
            StatKind::Disk => "Disk Space Used",
            StatKind::DiskIo => "Disk Read / Write",
            StatKind::Gpu => "GPU Usage",
            StatKind::Swap => "Swap Usage",
            StatKind::Temp => "Temperature",
            StatKind::Battery => "Battery Level",
            StatKind::CpuFreq => "CPU Frequency",
            StatKind::Processes => "Running Processes",
            StatKind::Uptime => "System Uptime",
        }
    }
}

#[derive(Debug, Clone)]
pub struct BreakdownItem {
    pub name: String,
    pub value: String,
    pub fraction: f32,
}

#[derive(Debug, Clone)]
pub struct StatDisplay {
    pub value: String,
    pub unit: Option<&'static str>,
    pub detail: String,
    pub progress: Option<f32>,
    pub is_high: bool,
    pub breakdown: Vec<BreakdownItem>,
}

impl Default for StatDisplay {
    fn default() -> Self {
        Self {
            value: "--".into(),
            unit: None,
            detail: "Collecting...".into(),
            progress: None,
            is_high: false,
            breakdown: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct StatsSnapshot {
    entries: HashMap<StatKind, StatDisplay>,
}

impl Default for StatsSnapshot {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
        }
    }
}

impl StatsSnapshot {
    pub fn get(&self, kind: StatKind) -> StatDisplay {
        self.entries.get(&kind).cloned().unwrap_or_default()
    }
}

pub struct StatsCollector {
    system: System,
    networks: Option<Networks>,
    disks: Option<Disks>,
    components: Option<Components>,
    gpus: Option<Gpus>,
    last_sample: Instant,
    last_proc_sample: Option<Instant>,
    proc_baseline_ready: bool,
}

impl StatsCollector {
    pub fn new() -> Self {
        let refresh = RefreshKind::nothing()
            .with_cpu(CpuRefreshKind::everything())
            .with_memory(MemoryRefreshKind::everything());
        let system = System::new_with_specifics(refresh)
            .unwrap_or_else(|_| System::new().expect("failed to initialize sysinfo::System"));
        let networks = Networks::new_with_refreshed_list().ok();
        let disks = Disks::new_with_refreshed_list().ok();
        let components = Components::new_with_refreshed_list().ok();
        let gpus = Gpus::new_with_refreshed_list().ok();

        Self {
            system,
            networks,
            disks,
            components,
            gpus,
            last_sample: Instant::now(),
            last_proc_sample: None,
            proc_baseline_ready: false,
        }
    }

    pub fn has_battery() -> bool {
        read_battery().is_some()
    }

    /// Returns true if a process refresh just established its first baseline and needs a quick follow-up for CPU/IO deltas.
    pub fn needs_proc_followup(&self) -> bool {
        !self.proc_baseline_ready
    }

    pub fn collect(&mut self, needed: &[StatKind], breakdown_kind: Option<StatKind>) -> StatsSnapshot {
        let now = Instant::now();
        let elapsed_secs = now
            .duration_since(self.last_sample)
            .as_secs_f64()
            .max(0.05);
        self.last_sample = now;

        self.system.refresh_cpu_usage();
        self.system.refresh_memory();

        let need_proc_count = needed.contains(&StatKind::Processes);
        let need_proc_breakdown = matches!(
            breakdown_kind,
            Some(StatKind::Cpu | StatKind::Memory | StatKind::DiskIo)
        );
        let mut proc_elapsed_secs = elapsed_secs;
        if need_proc_count || need_proc_breakdown {
            let mut prk = ProcessRefreshKind::nothing();
            if need_proc_breakdown {
                prk = prk.with_cpu().with_memory().with_disk_usage();
            }
            if let Some(prev) = self.last_proc_sample {
                proc_elapsed_secs = now.duration_since(prev).as_secs_f64().max(0.05);
                self.proc_baseline_ready = true;
            } else {
                self.proc_baseline_ready = false;
            }
            self.last_proc_sample = Some(now);
            self.system
                .refresh_processes_specifics(ProcessesToUpdate::All, true, prk);
        } else {
            self.last_proc_sample = None;
            self.proc_baseline_ready = false;
        }

        let mut entries = HashMap::with_capacity(StatKind::ALL.len());

        // CPU usage & frequency.
        let cpu_pct = self.system.global_cpu_usage().clamp(0.0, 100.0);
        let cores = self.system.cpus().len();
        let cpu_breakdown = if breakdown_kind == Some(StatKind::Cpu) {
            build_cpu_breakdown(&self.system, cores)
        } else {
            Vec::new()
        };
        entries.insert(
            StatKind::Cpu,
            StatDisplay {
                value: format!("{cpu_pct:.0}%"),
                unit: None,
                detail: format!("{cores} logical cores"),
                progress: Some((cpu_pct / 100.0).clamp(0.0, 1.0)),
                is_high: cpu_pct >= 80.0,
                breakdown: cpu_breakdown,
            },
        );

        let avg_mhz = if cores > 0 {
            self.system
                .cpus()
                .iter()
                .map(|c| c.frequency() as f64)
                .sum::<f64>()
                / cores as f64
        } else {
            0.0
        };
        if avg_mhz > 0.0 {
            let ghz = avg_mhz / 1000.0;
            entries.insert(
                StatKind::CpuFreq,
                StatDisplay {
                    value: format!("{ghz:.1}"),
                    unit: Some("GHz"),
                    detail: format!("Avg clock {avg_mhz:.0} MHz"),
                    progress: None,
                    is_high: false,
                    breakdown: Vec::new(),
                },
            );
        } else {
            entries.insert(
                StatKind::CpuFreq,
                StatDisplay {
                    value: "N/A".into(),
                    unit: None,
                    detail: "Clock unavailable".into(),
                    progress: None,
                    is_high: false,
                    breakdown: Vec::new(),
                },
            );
        }

        // Memory & Swap.
        let mem_total = self.system.total_memory();
        let mem_used = self.system.used_memory();
        let mem_pct = pct(mem_used, mem_total);
        let mem_breakdown = if breakdown_kind == Some(StatKind::Memory) {
            build_memory_breakdown(&self.system, mem_total)
        } else {
            Vec::new()
        };
        entries.insert(
            StatKind::Memory,
            StatDisplay {
                value: format!("{mem_pct:.0}%"),
                unit: None,
                detail: format!(
                    "{:.1} / {:.1} GB",
                    bytes_to_gb(mem_used),
                    bytes_to_gb(mem_total)
                ),
                progress: Some((mem_pct as f32 / 100.0).clamp(0.0, 1.0)),
                is_high: mem_pct >= 85.0,
                breakdown: mem_breakdown,
            },
        );

        let swap_total = self.system.total_swap();
        let swap_used = self.system.used_swap();
        if swap_total > 0 {
            let swap_pct = pct(swap_used, swap_total);
            entries.insert(
                StatKind::Swap,
                StatDisplay {
                    value: format!("{swap_pct:.0}%"),
                    unit: None,
                    detail: format!(
                        "{:.1} / {:.1} GB",
                        bytes_to_gb(swap_used),
                        bytes_to_gb(swap_total)
                    ),
                    progress: Some((swap_pct as f32 / 100.0).clamp(0.0, 1.0)),
                    is_high: swap_pct >= 75.0,
                    breakdown: Vec::new(),
                },
            );
        } else {
            entries.insert(
                StatKind::Swap,
                StatDisplay {
                    value: "0%".into(),
                    unit: None,
                    detail: "No swap configured".into(),
                    progress: Some(0.0),
                    is_high: false,
                    breakdown: Vec::new(),
                },
            );
        }

        // Network download/upload speed (MB/s, skipping loopback).
        let (rx_bytes, tx_bytes, iface_count) = if let Some(nets) = &mut self.networks {
            nets.refresh(true);
            let mut rx = 0u64;
            let mut tx = 0u64;
            let mut count = 0usize;
            for (name, data) in nets.iter() {
                if is_loopback_name(&name.to_string_lossy()) {
                    continue;
                }
                rx = rx.saturating_add(data.received());
                tx = tx.saturating_add(data.transmitted());
                count += 1;
            }
            (rx, tx, count)
        } else {
            (0, 0, 0)
        };
        let down_mb = calc_rate_mb(rx_bytes, elapsed_secs);
        let up_mb = calc_rate_mb(tx_bytes, elapsed_secs);
        entries.insert(
            StatKind::NetDown,
            StatDisplay {
                value: format_mb_speed(down_mb),
                unit: Some("MB/s"),
                detail: format!("{iface_count} interface(s)"),
                progress: Some((down_mb / 50.0).sqrt().clamp(0.0, 1.0) as f32),
                is_high: down_mb >= 50.0,
                breakdown: Vec::new(),
            },
        );
        entries.insert(
            StatKind::NetUp,
            StatDisplay {
                value: format_mb_speed(up_mb),
                unit: Some("MB/s"),
                detail: format!("{iface_count} interface(s)"),
                progress: Some((up_mb / 50.0).sqrt().clamp(0.0, 1.0) as f32),
                is_high: up_mb >= 50.0,
                breakdown: Vec::new(),
            },
        );

        // Disk capacity & IO throughput.
        if let Some(disks) = &mut self.disks {
            disks.refresh_specifics(true, DiskRefreshKind::everything());
            let mut total = 0u64;
            let mut avail = 0u64;
            let mut read_b = 0u64;
            let mut write_b = 0u64;
            let mut count = 0usize;
            let mut drive_rows: Vec<(String, f64)> = Vec::new();
            for disk in disks.iter() {
                let d_total = disk.total_space();
                if d_total == 0 {
                    continue;
                }
                let d_avail = disk.available_space();
                let d_used = d_total.saturating_sub(d_avail);
                total = total.saturating_add(d_total);
                avail = avail.saturating_add(d_avail);
                let usage = disk.usage();
                read_b = read_b.saturating_add(usage.read_bytes);
                write_b = write_b.saturating_add(usage.written_bytes);
                count += 1;
                if breakdown_kind == Some(StatKind::Disk) {
                    let mount = disk
                        .mount_point()
                        .to_string_lossy()
                        .trim_end_matches(['\\', '/'])
                        .to_string();
                    let label = if mount.is_empty() {
                        disk.name().to_string_lossy().to_string()
                    } else {
                        mount
                    };
                    drive_rows.push((label, d_used as f64));
                }
            }
            let used = total.saturating_sub(avail);
            let disk_pct = pct(used, total);
            let disk_breakdown = if breakdown_kind == Some(StatKind::Disk) {
                top_n_with_other(drive_rows, 3, total as f64, |v| {
                    format!("{:.0} GB", bytes_to_gb(v as u64))
                })
            } else {
                Vec::new()
            };
            entries.insert(
                StatKind::Disk,
                StatDisplay {
                    value: format!("{disk_pct:.0}%"),
                    unit: None,
                    detail: format!(
                        "{:.0} / {:.0} GB ({count} drives)",
                        bytes_to_gb(used),
                        bytes_to_gb(total)
                    ),
                    progress: Some((disk_pct as f32 / 100.0).clamp(0.0, 1.0)),
                    is_high: disk_pct >= 90.0,
                    breakdown: disk_breakdown,
                },
            );
            let read_mb = calc_rate_mb(read_b, elapsed_secs);
            let write_mb = calc_rate_mb(write_b, elapsed_secs);
            let total_io = read_mb + write_mb;
            let io_breakdown = if breakdown_kind == Some(StatKind::DiskIo) {
                build_disk_io_breakdown(&self.system, proc_elapsed_secs)
            } else {
                Vec::new()
            };
            entries.insert(
                StatKind::DiskIo,
                StatDisplay {
                    value: format_mb_speed(total_io),
                    unit: Some("MB/s"),
                    detail: format!("R {read_mb:.2} / W {write_mb:.2} MB/s"),
                    progress: Some((total_io / 250.0).sqrt().clamp(0.0, 1.0) as f32),
                    is_high: total_io >= 250.0,
                    breakdown: io_breakdown,
                },
            );
        }

        // GPU utilization.
        let gpu_entry = if let Some(gpus) = &mut self.gpus {
            gpus.refresh(true);
            let mut best: Option<(f32, String)> = None;
            for gpu in gpus.iter() {
                let model = gpu
                    .model()
                    .or_else(|| gpu.vendor())
                    .unwrap_or("GPU")
                    .to_string();
                if let Some(u) = gpu.usage() {
                    if best.as_ref().is_none_or(|(b, _)| u > *b) {
                        best = Some((u, model));
                    }
                } else if best.is_none() {
                    best = Some((-1.0, model));
                }
            }
            match best {
                Some((u, model)) if u >= 0.0 => StatDisplay {
                    value: format!("{u:.0}%"),
                    unit: None,
                    detail: model,
                    progress: Some((u / 100.0).clamp(0.0, 1.0)),
                    is_high: u >= 85.0,
                    breakdown: Vec::new(),
                },
                Some((_, model)) => StatDisplay {
                    value: "N/A".into(),
                    unit: None,
                    detail: format!("{model} (usage unavailable)"),
                    progress: None,
                    is_high: false,
                    breakdown: Vec::new(),
                },
                None => StatDisplay {
                    value: "N/A".into(),
                    unit: None,
                    detail: "No GPU sensor".into(),
                    progress: None,
                    is_high: false,
                    breakdown: Vec::new(),
                },
            }
        } else {
            StatDisplay {
                value: "N/A".into(),
                unit: None,
                detail: "GPU unavailable".into(),
                progress: None,
                is_high: false,
                breakdown: Vec::new(),
            }
        };
        entries.insert(StatKind::Gpu, gpu_entry);

        // Temperature (prefer CPU sensor, else hottest valid sensor).
        let temp_entry = if let Some(comps) = &mut self.components {
            comps.refresh(true);
            let mut cpu_temp: Option<(f32, String)> = None;
            let mut max_temp: Option<(f32, String)> = None;
            for comp in comps.iter() {
                let Some(t) = comp.temperature() else {
                    continue;
                };
                if !(0.0..150.0).contains(&t) {
                    continue;
                }
                let label = comp.label().to_string();
                if label.to_ascii_lowercase().contains("cpu")
                    && cpu_temp.as_ref().is_none_or(|(b, _)| t > *b)
                {
                    cpu_temp = Some((t, label.clone()));
                }
                if max_temp.as_ref().is_none_or(|(b, _)| t > *b) {
                    max_temp = Some((t, label));
                }
            }
            match cpu_temp.or(max_temp) {
                Some((t, label)) => StatDisplay {
                    value: format!("{t:.0}°C"),
                    unit: None,
                    detail: label,
                    progress: Some((t / 100.0).clamp(0.0, 1.0)),
                    is_high: t >= 80.0,
                    breakdown: Vec::new(),
                },
                None => StatDisplay {
                    value: "N/A".into(),
                    unit: None,
                    detail: "No thermal sensor".into(),
                    progress: None,
                    is_high: false,
                    breakdown: Vec::new(),
                },
            }
        } else {
            StatDisplay {
                value: "N/A".into(),
                unit: None,
                detail: "Sensor unavailable".into(),
                progress: None,
                is_high: false,
                breakdown: Vec::new(),
            }
        };
        entries.insert(StatKind::Temp, temp_entry);

        // Battery (Windows API via kernel32, zero extra crates).
        let bat_entry = match read_battery() {
            Some(bat) => StatDisplay {
                value: format!("{}%", bat.percent),
                unit: bat.charging.then_some("CHG"),
                detail: if bat.charging {
                    format!("Plugged in ({}%)", bat.percent)
                } else {
                    format!("On battery ({}%)", bat.percent)
                },
                progress: Some((bat.percent as f32 / 100.0).clamp(0.0, 1.0)),
                is_high: !bat.charging && bat.percent <= 20,
                breakdown: Vec::new(),
            },
            None => StatDisplay {
                value: "AC".into(),
                unit: None,
                detail: "No battery detected".into(),
                progress: None,
                is_high: false,
                breakdown: Vec::new(),
            },
        };
        entries.insert(StatKind::Battery, bat_entry);

        // Processes.
        let proc_entry = if need_proc_count || need_proc_breakdown {
            let count = self.system.processes().len();
            StatDisplay {
                value: count.to_string(),
                unit: None,
                detail: "Active processes".into(),
                progress: None,
                is_high: false,
                breakdown: Vec::new(),
            }
        } else {
            StatDisplay {
                value: "--".into(),
                unit: None,
                detail: "Enable to sample".into(),
                progress: None,
                is_high: false,
                breakdown: Vec::new(),
            }
        };
        entries.insert(StatKind::Processes, proc_entry);

        // Uptime.
        let uptime_secs = System::uptime().unwrap_or(0);
        entries.insert(
            StatKind::Uptime,
            StatDisplay {
                value: format_uptime(uptime_secs),
                unit: None,
                detail: format!("{}m total", uptime_secs / 60),
                progress: None,
                is_high: false,
                breakdown: Vec::new(),
            },
        );

        StatsSnapshot { entries }
    }
}

fn normalize_app_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(stem) = trimmed.strip_suffix(".exe") {
        stem.to_string()
    } else if let Some(stem) = trimmed.strip_suffix(".EXE") {
        stem.to_string()
    } else if trimmed.len() > 4 && trimmed[trimmed.len() - 4..].eq_ignore_ascii_case(".exe") {
        trimmed[..trimmed.len() - 4].to_string()
    } else {
        trimmed.to_string()
    }
}

fn is_idle_process(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower == "system idle process" || lower == "idle"
}

fn build_cpu_breakdown(system: &System, cores: usize) -> Vec<BreakdownItem> {
    let core_div = cores.max(1) as f64;
    let mut by_app: HashMap<String, f64> = HashMap::new();
    for proc in system.processes().values() {
        let name = normalize_app_name(&proc.name().to_string_lossy());
        if name.is_empty() || is_idle_process(&name) {
            continue;
        }
        let pct = (proc.cpu_usage() as f64) / core_div;
        if pct > 0.0 {
            *by_app.entry(name).or_insert(0.0) += pct;
        }
    }
    let rows: Vec<(String, f64)> = by_app.into_iter().collect();
    let total: f64 = rows.iter().map(|(_, v)| *v).sum::<f64>().max(1.0);
    top_n_with_other(rows, 3, total, |v| {
        if v >= 10.0 {
            format!("{v:.0}%")
        } else {
            format!("{v:.1}%")
        }
    })
}

fn build_memory_breakdown(system: &System, mem_total: u64) -> Vec<BreakdownItem> {
    let mut by_app: HashMap<String, f64> = HashMap::new();
    for proc in system.processes().values() {
        let name = normalize_app_name(&proc.name().to_string_lossy());
        if name.is_empty() || is_idle_process(&name) {
            continue;
        }
        let bytes = proc.memory() as f64;
        if bytes > 0.0 {
            *by_app.entry(name).or_insert(0.0) += bytes;
        }
    }
    let rows: Vec<(String, f64)> = by_app.into_iter().collect();
    let total: f64 = (mem_total as f64)
        .max(rows.iter().map(|(_, v)| *v).sum::<f64>())
        .max(1.0);
    top_n_with_other(rows, 3, total, |v| format_bytes_compact(v as u64))
}

fn build_disk_io_breakdown(system: &System, elapsed_secs: f64) -> Vec<BreakdownItem> {
    let mut by_app: HashMap<String, f64> = HashMap::new();
    for proc in system.processes().values() {
        let name = normalize_app_name(&proc.name().to_string_lossy());
        if name.is_empty() || is_idle_process(&name) {
            continue;
        }
        let usage = proc.disk_usage();
        let bytes = usage.read_bytes.saturating_add(usage.written_bytes);
        if bytes > 0 {
            let mb_s = calc_rate_mb(bytes, elapsed_secs);
            *by_app.entry(name).or_insert(0.0) += mb_s;
        }
    }
    let rows: Vec<(String, f64)> = by_app.into_iter().collect();
    let total: f64 = rows.iter().map(|(_, v)| *v).sum::<f64>().max(0.01);
    top_n_with_other(rows, 3, total, |v| format!("{} MB/s", format_mb_speed(v)))
}

pub fn top_n_with_other<F>(
    mut rows: Vec<(String, f64)>,
    n: usize,
    scale_total: f64,
    fmt: F,
) -> Vec<BreakdownItem>
where
    F: Fn(f64) -> String,
{
    rows.retain(|(_, v)| *v > 0.0);
    rows.sort_by(|a, b| b.1.total_cmp(&a.1));
    let denom = scale_total.max(rows.first().map(|(_, v)| *v).unwrap_or(1.0)).max(1e-6);

    let mut items = Vec::with_capacity(n + 1);
    for (name, val) in rows.iter().take(n) {
        items.push(BreakdownItem {
            name: name.clone(),
            value: fmt(*val),
            fraction: (*val / denom).clamp(0.0, 1.0) as f32,
        });
    }
    if rows.len() > n {
        let other_sum: f64 = rows.iter().skip(n).map(|(_, v)| *v).sum();
        if other_sum > 0.0 {
            items.push(BreakdownItem {
                name: "Other".into(),
                value: fmt(other_sum),
                fraction: (other_sum / denom).clamp(0.0, 1.0) as f32,
            });
        }
    }
    items
}

pub fn format_bytes_compact(bytes: u64) -> String {
    let gb = bytes as f64 / 1_073_741_824.0;
    if gb >= 10.0 {
        format!("{gb:.0} GB")
    } else if gb >= 1.0 {
        format!("{gb:.1} GB")
    } else {
        let mb = bytes as f64 / 1_048_576.0;
        format!("{mb:.0} MB")
    }
}

pub fn pct(used: u64, total: u64) -> f64 {
    if total == 0 {
        0.0
    } else {
        ((used as f64 / total as f64) * 100.0).clamp(0.0, 100.0)
    }
}

fn bytes_to_gb(bytes: u64) -> f64 {
    bytes as f64 / 1_073_741_824.0
}

pub fn calc_rate_mb(bytes_delta: u64, elapsed_secs: f64) -> f64 {
    if elapsed_secs <= 0.0 {
        0.0
    } else {
        (bytes_delta as f64 / elapsed_secs) / 1_000_000.0
    }
}

pub fn format_mb_speed(mb_per_sec: f64) -> String {
    if mb_per_sec >= 100.0 {
        format!("{mb_per_sec:.0}")
    } else if mb_per_sec >= 10.0 {
        format!("{mb_per_sec:.1}")
    } else {
        format!("{mb_per_sec:.2}")
    }
}

pub fn format_uptime(secs: u64) -> String {
    let mins = secs / 60;
    let hours = mins / 60;
    let days = hours / 24;
    if days > 0 {
        format!("{days}d{}h", hours % 24)
    } else if hours > 0 {
        format!("{hours}h{}m", mins % 60)
    } else {
        format!("{mins}m")
    }
}

fn is_loopback_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower == "lo" || lower.contains("loopback")
}

struct BatteryInfo {
    percent: u8,
    charging: bool,
}

#[cfg(target_os = "windows")]
fn read_battery() -> Option<BatteryInfo> {
    #[repr(C)]
    struct SystemPowerStatus {
        ac_line_status: u8,
        battery_flag: u8,
        battery_life_percent: u8,
        system_status_flag: u8,
        battery_life_time: u32,
        battery_full_life_time: u32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemPowerStatus(lp_system_power_status: *mut SystemPowerStatus) -> i32;
    }

    let mut status = SystemPowerStatus {
        ac_line_status: 255,
        battery_flag: 255,
        battery_life_percent: 255,
        system_status_flag: 0,
        battery_life_time: 0,
        battery_full_life_time: 0,
    };

    // SAFETY: status is a properly initialized stack struct matching Win32 SYSTEM_POWER_STATUS.
    let ok = unsafe { GetSystemPowerStatus(&mut status) };
    if ok == 0 || status.battery_flag == 128 || status.battery_flag == 255 || status.battery_life_percent > 100 {
        return None;
    }
    Some(BatteryInfo {
        percent: status.battery_life_percent,
        charging: status.ac_line_status == 1 || (status.battery_flag & 8) != 0,
    })
}

#[cfg(not(target_os = "windows"))]
fn read_battery() -> Option<BatteryInfo> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_mb_speed_compactly() {
        assert_eq!(format_mb_speed(0.0), "0.00");
        assert_eq!(format_mb_speed(1.234), "1.23");
        assert_eq!(format_mb_speed(14.56), "14.6");
        assert_eq!(format_mb_speed(128.4), "128");
    }

    #[test]
    fn calculates_mb_rate_and_pct_safely() {
        assert!((calc_rate_mb(2_500_000, 0.5) - 5.0).abs() < 1e-6);
        assert_eq!(calc_rate_mb(1_000, 0.0), 0.0);
        assert_eq!(pct(50, 0), 0.0);
        assert!((pct(30, 120) - 25.0).abs() < 1e-6);
        assert_eq!(pct(200, 100), 100.0);
    }

    #[test]
    fn formats_uptime_compactly() {
        assert_eq!(format_uptime(0), "0m");
        assert_eq!(format_uptime(45 * 60), "45m");
        assert_eq!(format_uptime(3 * 3600 + 12 * 60), "3h12m");
        assert_eq!(format_uptime(2 * 86400 + 5 * 3600), "2d5h");
    }

    #[test]
    fn top_n_with_other_aggregates_remaining_rows() {
        let rows = vec![
            ("chrome".into(), 20.0),
            ("code".into(), 10.0),
            ("discord".into(), 5.0),
            ("explorer".into(), 3.0),
            ("node".into(), 2.0),
        ];
        let items = top_n_with_other(rows, 3, 40.0, |v| format!("{v:.0}%"));
        assert_eq!(items.len(), 4);
        assert_eq!(items[0].name, "chrome");
        assert_eq!(items[0].value, "20%");
        assert_eq!(items[3].name, "Other");
        assert_eq!(items[3].value, "5%");
    }

    #[test]
    fn normalizes_windows_exe_names() {
        assert_eq!(normalize_app_name("chrome.exe"), "chrome");
        assert_eq!(normalize_app_name("Code.EXE"), "Code");
        assert_eq!(normalize_app_name("System"), "System");
    }
}
