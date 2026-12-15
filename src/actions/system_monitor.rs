//! 1:1 port of `actions/system_monitor.py` with zero-subprocess NVML GPU loading,
//! sysinfo CPU/RAM/network/uptime/processes, and threshold cooldown alerts.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use sysinfo::{Components, Networks, ProcessesToUpdate, System};

const COOLDOWN_SECS: u64 = 300;
const CPU_STREAK_REQ: u32 = 3;

#[derive(Debug, Clone)]
pub struct SysSnapshot {
    pub cpu_percent: f32,
    pub mem_percent: f32,
    pub mem_used_gb: f32,
    pub mem_total_gb: f32,
    pub net_mb_s: f32,
    pub gpu_percent: f32,
    pub cpu_temp_c: f32,
    pub uptime: String,
    pub process_count: usize,
}

impl Default for SysSnapshot {
    fn default() -> Self {
        Self {
            cpu_percent: 0.0,
            mem_percent: 0.0,
            mem_used_gb: 0.0,
            mem_total_gb: 0.0,
            net_mb_s: 0.0,
            gpu_percent: -1.0,
            cpu_temp_c: -1.0,
            uptime: "00:00".to_string(),
            process_count: 0,
        }
    }
}

#[repr(C)]
struct NvmlUtil {
    gpu: u32,
    memory: u32,
}

struct NvmlHandle {
    _lib: libloading::Library,
    get_handle: unsafe extern "C" fn(u32, *mut *mut c_void) -> i32,
    get_util: unsafe extern "C" fn(*mut c_void, *mut NvmlUtil) -> i32,
}

unsafe impl Send for NvmlHandle {}
unsafe impl Sync for NvmlHandle {}

static NVML: OnceLock<Option<NvmlHandle>> = OnceLock::new();

pub fn query_nvml_gpu_percent() -> f32 {
    let handle = NVML.get_or_init(|| unsafe {
        for name in ["nvml.dll", r"C:\Windows\System32\nvml.dll"] {
            if let Ok(lib) = libloading::Library::new(name) {
                let init_ok = lib
                    .get::<unsafe extern "C" fn() -> i32>(b"nvmlInit_v2\0")
                    .map(|f| f() == 0)
                    .unwrap_or(false);
                if !init_ok {
                    continue;
                }
                let gh = lib
                    .get::<unsafe extern "C" fn(u32, *mut *mut c_void) -> i32>(
                        b"nvmlDeviceGetHandleByIndex_v2\0",
                    )
                    .ok()
                    .map(|s| *s);
                let gu = lib
                    .get::<unsafe extern "C" fn(*mut c_void, *mut NvmlUtil) -> i32>(
                        b"nvmlDeviceGetUtilizationRates\0",
                    )
                    .ok()
                    .map(|s| *s);
                if let (Some(get_handle), Some(get_util)) = (gh, gu) {
                    return Some(NvmlHandle {
                        _lib: lib,
                        get_handle,
                        get_util,
                    });
                }
            }
        }
        None
    });

    if let Some(h) = handle {
        unsafe {
            let mut dev: *mut c_void = std::ptr::null_mut();
            if (h.get_handle)(0, &mut dev) == 0 && !dev.is_null() {
                let mut util = NvmlUtil { gpu: 0, memory: 0 };
                if (h.get_util)(dev, &mut util) == 0 {
                    return util.gpu as f32;
                }
            }
        }
    }
    -1.0
}

pub fn format_uptime_hhmm(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    format!("{h:02}:{m:02}")
}

fn read_cpu_temp_c(components: &mut Components) -> f32 {
    components.refresh();
    let mut best_cpu = -1.0f32;
    let mut best_any = -1.0f32;
    for comp in components.iter() {
        let t = comp.temperature();
        if !(1.0..=125.0).contains(&t) {
            continue;
        }
        let lbl = comp.label().to_ascii_lowercase();
        if lbl.contains("cpu")
            || lbl.contains("package")
            || lbl.contains("core")
            || lbl.contains("tctl")
            || lbl.contains("tdie")
            || lbl.contains("acpi")
            || lbl.contains("tz")
        {
            best_cpu = best_cpu.max(t);
        }
        best_any = best_any.max(t);
    }
    if best_cpu > 0.0 {
        best_cpu
    } else {
        best_any
    }
}

pub fn get_system_status_json() -> Value {
    let mut sys = System::new_all();
    let mut comps = Components::new_with_refreshed_list();
    std::thread::sleep(Duration::from_millis(200));
    sys.refresh_cpu_usage();
    sys.refresh_memory();

    let cpu = (sys.global_cpu_usage() * 10.0).round() / 10.0;
    let total_b = sys.total_memory() as f64;
    let used_b = sys.used_memory() as f64;
    let ram_pct = if total_b > 0.0 {
        ((used_b / total_b) * 1000.0).round() / 10.0
    } else {
        0.0
    };
    let used_gb = ((used_b / 1_073_741_824.0) * 10.0).round() / 10.0;
    let total_gb = ((total_b / 1_073_741_824.0) * 10.0).round() / 10.0;
    let gpu = query_nvml_gpu_percent();
    let temp = read_cpu_temp_c(&mut comps);
    let up = System::uptime();
    let h = up / 3600;
    let m = (up % 3600) / 60;
    let procs = sys.processes().len();

    json!({
        "cpu_percent": cpu,
        "ram_percent": ram_pct,
        "ram_used_gb": used_gb,
        "ram_total_gb": total_gb,
        "cpu_temp_c": if temp >= 0.0 { json!((temp * 10.0).round() / 10.0) } else { Value::Null },
        "gpu_percent": if gpu >= 0.0 { json!((gpu * 10.0).round() / 10.0) } else { Value::Null },
        "uptime": format!("{h}h {m}m"),
        "process_count": procs
    })
}

pub struct LiveMetricsSampler {
    sys: System,
    nets: Networks,
    comps: Components,
    last_t: Instant,
}

impl LiveMetricsSampler {
    pub fn new() -> Self {
        let mut sys = System::new();
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        sys.refresh_processes(ProcessesToUpdate::All, true);
        let nets = Networks::new_with_refreshed_list();
        let comps = Components::new_with_refreshed_list();
        Self {
            sys,
            nets,
            comps,
            last_t: Instant::now(),
        }
    }

    pub fn sample(&mut self) -> SysSnapshot {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        self.sys.refresh_processes(ProcessesToUpdate::All, true);
        self.nets.refresh();

        let dt = self.last_t.elapsed().as_secs_f32().max(0.05);
        self.last_t = Instant::now();

        let mut net_bytes = 0u64;
        for (_, data) in &self.nets {
            net_bytes = net_bytes.saturating_add(data.received() + data.transmitted());
        }
        let net_mb_s = (net_bytes as f32 / (1024.0 * 1024.0)) / dt;

        let total_b = self.sys.total_memory() as f32;
        let used_b = self.sys.used_memory() as f32;
        let mem_pct = if total_b > 0.0 {
            (used_b / total_b) * 100.0
        } else {
            0.0
        };

        SysSnapshot {
            cpu_percent: self.sys.global_cpu_usage().clamp(0.0, 100.0),
            mem_percent: mem_pct.clamp(0.0, 100.0),
            mem_used_gb: used_b / 1_073_741_824.0,
            mem_total_gb: total_b / 1_073_741_824.0,
            net_mb_s,
            gpu_percent: query_nvml_gpu_percent(),
            cpu_temp_c: read_cpu_temp_c(&mut self.comps),
            uptime: format_uptime_hhmm(System::uptime()),
            process_count: self.sys.processes().len(),
        }
    }
}

pub struct SystemMonitor {
    sys: System,
    comps: Components,
    thresholds: HashMap<&'static str, f32>,
    last_alert: HashMap<&'static str, Instant>,
    cpu_streak: u32,
}

impl SystemMonitor {
    pub fn new(custom: Option<HashMap<&'static str, f32>>) -> Self {
        let mut thresholds = HashMap::from([
            ("cpu", 90.0),
            ("ram", 90.0),
            ("temp", 85.0),
            ("gpu", 95.0),
        ]);
        if let Some(c) = custom {
            thresholds.extend(c);
        }
        let mut sys = System::new();
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        let comps = Components::new_with_refreshed_list();
        Self {
            sys,
            comps,
            thresholds,
            last_alert: HashMap::new(),
            cpu_streak: 0,
        }
    }

    fn can_alert(&self, key: &str) -> bool {
        match self.last_alert.get(key) {
            None => true,
            Some(t) => t.elapsed() > Duration::from_secs(COOLDOWN_SECS),
        }
    }

    pub fn check(&mut self) -> Option<String> {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();

        let cpu = self.sys.global_cpu_usage();
        let total = self.sys.total_memory() as f32;
        let ram = if total > 0.0 {
            (self.sys.used_memory() as f32 / total) * 100.0
        } else {
            0.0
        };
        let gpu = query_nvml_gpu_percent();
        let temp = read_cpu_temp_c(&mut self.comps);

        let mut alerts = Vec::new();
        let now = Instant::now();

        if cpu >= self.thresholds["cpu"] {
            self.cpu_streak += 1;
            if self.cpu_streak >= CPU_STREAK_REQ && self.can_alert("cpu") {
                alerts.push(format!(
                    "[SYSTEM_ALERT] CPU usage has been critically high ({cpu:.0}%) for several seconds. Warn the user in their language and suggest closing heavy applications."
                ));
                self.last_alert.insert("cpu", now);
                self.cpu_streak = 0;
            }
        } else {
            self.cpu_streak = 0;
        }

        if ram >= self.thresholds["ram"] && self.can_alert("ram") {
            alerts.push(format!(
                "[SYSTEM_ALERT] RAM is at {ram:.0}% — nearly exhausted. Warn the user in their language and suggest freeing memory."
            ));
            self.last_alert.insert("ram", now);
        }

        if temp >= 0.0 && temp >= self.thresholds["temp"] && self.can_alert("temp") {
            alerts.push(format!(
                "[SYSTEM_ALERT] CPU temperature is high ({temp:.0}°C). Warn the user in their language and suggest checking cooling."
            ));
            self.last_alert.insert("temp", now);
        }

        if gpu >= 0.0 && gpu >= self.thresholds["gpu"] && self.can_alert("gpu") {
            alerts.push(format!(
                "[SYSTEM_ALERT] GPU load is at {gpu:.0}%. Briefly inform the user in their language."
            ));
            self.last_alert.insert("gpu", now);
        }

        if alerts.is_empty() {
            None
        } else {
            Some(alerts.join(" "))
        }
    }
}
