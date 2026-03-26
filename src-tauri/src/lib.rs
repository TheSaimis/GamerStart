mod settings;

use serde::Serialize;
use std::sync::{Mutex, OnceLock};
use sysinfo::{
    CpuRefreshKind, Disks, MemoryRefreshKind, RefreshKind, System, MINIMUM_CPU_UPDATE_INTERVAL,
};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct DiskStat {
    pub mount: String,
    pub total_bytes: u64,
    pub used_bytes: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub cpu_short: String,
    pub gpu_short: String,
    pub ram_short: String,
    pub storage_short: String,
    pub cpu_percent: f32,
    pub ram_used_bytes: u64,
    pub ram_total_bytes: u64,
    pub gpu_load_percent: Option<f32>,
    pub boot_used_bytes: u64,
    pub boot_total_bytes: u64,
    pub disks: Vec<DiskStat>,
}

#[derive(Clone)]
struct HardwareLabels {
    cpu_short: String,
    gpu_short: String,
    ram_short: String,
    storage_short: String,
}

static HARDWARE: OnceLock<HardwareLabels> = OnceLock::new();
static NVML: OnceLock<Option<nvml_wrapper::Nvml>> = OnceLock::new();

fn hardware_labels() -> &'static HardwareLabels {
    HARDWARE.get_or_init(detect_hardware)
}

fn detect_hardware() -> HardwareLabels {
    #[cfg(windows)]
    {
        detect_hardware_windows().unwrap_or_else(detect_hardware_sysinfo)
    }
    #[cfg(not(windows))]
    {
        detect_hardware_sysinfo()
    }
}

fn detect_hardware_sysinfo() -> HardwareLabels {
    let mut sys = System::new_with_specifics(
        RefreshKind::nothing()
            .with_cpu(CpuRefreshKind::everything())
            .with_memory(MemoryRefreshKind::everything()),
    );
    sys.refresh_cpu_list(CpuRefreshKind::everything());
    let cpu_short = sys
        .cpus()
        .first()
        .map(|c| shorten_label(&clean_cpu(c.brand()), 36))
        .unwrap_or_else(|| "CPU".to_string());

    let total = sys.total_memory();
    let ram_short = format_ram_short(total, None);

    HardwareLabels {
        cpu_short,
        gpu_short: "GPU".to_string(),
        ram_short,
        storage_short: "Storage".to_string(),
    }
}

#[cfg(windows)]
fn detect_hardware_windows() -> Option<HardwareLabels> {
    use serde::Deserialize;
    use wmi::{COMLibrary, WMIConnection};

    let com = COMLibrary::new().ok()?;
    let wmi = WMIConnection::new(com.into()).ok()?;

    #[derive(Deserialize)]
    struct CpuRow {
        #[serde(rename = "Name")]
        name: Option<String>,
    }
    let cpus: Vec<CpuRow> = wmi
        .raw_query("SELECT Name FROM Win32_Processor")
        .unwrap_or_default();
    let cpu_raw = cpus
        .into_iter()
        .find_map(|r| r.name)
        .filter(|s| !s.trim().is_empty())?;
    let cpu_short = shorten_label(&clean_cpu(&cpu_raw), 36);

    #[derive(Deserialize)]
    struct GpuRow {
        #[serde(rename = "Name")]
        name: Option<String>,
    }
    let gpus: Vec<GpuRow> = wmi
        .raw_query("SELECT Name FROM Win32_VideoController")
        .unwrap_or_default();
    let gpu_raw = gpus
        .into_iter()
        .filter_map(|r| r.name)
        .find(|n| !n.trim().is_empty() && !n.to_lowercase().contains("microsoft"))
        .unwrap_or_else(|| "GPU".to_string());
    let gpu_short = shorten_label(&clean_gpu(&gpu_raw), 32);

    #[derive(Deserialize)]
    struct MemRow {
        #[serde(rename = "Capacity")]
        capacity: Option<u64>,
        #[serde(rename = "SMBIOSMemoryType")]
        smbios_type: Option<u16>,
    }
    let mems: Vec<MemRow> = wmi
        .raw_query("SELECT Capacity, SMBIOSMemoryType FROM Win32_PhysicalMemory")
        .unwrap_or_default();
    let total_cap: u64 = mems.iter().filter_map(|m| m.capacity).sum();
    let ddr = mems
        .iter()
        .find_map(|m| m.smbios_type)
        .map(ddr_label)
        .unwrap_or("RAM");
    let ram_short = format_ram_short(total_cap, Some(ddr));

    #[derive(Deserialize)]
    struct DiskRow {
        #[serde(rename = "Model")]
        model: Option<String>,
        #[serde(rename = "MediaType")]
        media_type: Option<String>,
    }
    let disks_wmi: Vec<DiskRow> = wmi
        .raw_query("SELECT Model, MediaType FROM Win32_DiskDrive")
        .unwrap_or_default();
    let storage_short = disks_wmi
        .into_iter()
        .find_map(|d| {
            let m = d.model?.trim().to_string();
            if m.is_empty() {
                return None;
            }
            let mt = d.media_type.as_deref().unwrap_or("");
            let kind = if mt.to_lowercase().contains("ssd")
                || m.to_uppercase().contains("SSD")
                || m.to_uppercase().contains("NVME")
            {
                "SSD"
            } else if mt.to_lowercase().contains("removable") {
                "Removable"
            } else {
                "HDD"
            };
            Some(shorten_label(
                &format!("{kind} · {}", clean_disk_model(&m)),
                36,
            ))
        })
        .unwrap_or_else(|| "Storage".to_string());

    Some(HardwareLabels {
        cpu_short,
        gpu_short,
        ram_short,
        storage_short,
    })
}

fn ddr_label(t: u16) -> &'static str {
    match t {
        20 | 21 => "DDR",
        24 => "DDR3",
        26 => "DDR4",
        34 => "DDR5",
        _ => "RAM",
    }
}

fn format_ram_short(total_bytes: u64, ddr: Option<&str>) -> String {
    let gb = (total_bytes as f64 / (1024.0 * 1024.0 * 1024.0)).round() as u64;
    match ddr {
        Some(d) if d != "RAM" && d != "DDR" => format!("{gb} GB {d}"),
        _ if total_bytes > 0 => format!("{gb} GB RAM"),
        _ => "RAM".to_string(),
    }
}

fn clean_cpu(s: &str) -> String {
    s.replace("Intel(R) Core(TM)", "Intel")
        .replace("Intel(R) Xeon(R)", "Xeon")
        .replace("AMD Ryzen(TM)", "Ryzen")
        .replace("  ", " ")
        .trim()
        .to_string()
}

fn clean_gpu(s: &str) -> String {
    s.replace("NVIDIA GeForce RTX", "RTX")
        .replace("NVIDIA GeForce GTX", "GTX")
        .replace("NVIDIA GeForce ", "")
        .replace("NVIDIA ", "")
        .replace("AMD Radeon RX", "RX")
        .replace("AMD Radeon(TM) ", "Radeon ")
        .replace("  ", " ")
        .trim()
        .to_string()
}

fn clean_disk_model(s: &str) -> String {
    s.replace(" SCSI Disk Device", "")
        .replace(" ATA Device", "")
        .trim()
        .to_string()
}

fn shorten_label(s: &str, max_chars: usize) -> String {
    let t = s.trim();
    if t.is_empty() {
        return "—".to_string();
    }
    let n = t.chars().count();
    if n <= max_chars {
        return t.to_string();
    }
    format!(
        "{}…",
        t.chars().take(max_chars.saturating_sub(1)).collect::<String>()
    )
}

fn nvml() -> Option<&'static nvml_wrapper::Nvml> {
    NVML.get_or_init(|| nvml_wrapper::Nvml::init().ok())
        .as_ref()
}

fn gpu_load_percent() -> Option<f32> {
    nvml().and_then(|n| {
        n.device_by_index(0)
            .ok()
            .and_then(|d| d.utilization_rates().ok())
            .map(|u| u.gpu as f32)
    })
}

fn boot_disk_stats(disks: &[DiskStat]) -> (u64, u64) {
    let win = disks.iter().find(|d| d.mount.eq_ignore_ascii_case("C:\\"));
    let any = disks.first();
    let d = win.or(any);
    match d {
        Some(x) => (x.used_bytes, x.total_bytes),
        None => (0, 0),
    }
}

struct Collector {
    sys: System,
    disks: Disks,
}

impl Collector {
    fn new() -> Self {
        Self {
            sys: System::new_with_specifics(
                RefreshKind::nothing()
                    .with_cpu(CpuRefreshKind::everything())
                    .with_memory(MemoryRefreshKind::everything()),
            ),
            disks: Disks::new_with_refreshed_list(),
        }
    }

    fn sample(&mut self) -> Stats {
        let hw = hardware_labels();

        self.sys.refresh_memory();
        self.sys.refresh_cpu_all();
        std::thread::sleep(MINIMUM_CPU_UPDATE_INTERVAL);
        self.sys.refresh_cpu_all();

        self.disks.refresh(true);

        let cpu_percent = self.sys.global_cpu_usage();
        let ram_used_bytes = self.sys.used_memory();
        let ram_total_bytes = self.sys.total_memory();

        let mut disks_out = Vec::new();
        for d in self.disks.list() {
            let total = d.total_space();
            let avail = d.available_space();
            if total == 0 {
                continue;
            }
            let used = total.saturating_sub(avail);
            let mount = d
                .mount_point()
                .to_str()
                .unwrap_or("?")
                .to_string();
            disks_out.push(DiskStat {
                mount,
                total_bytes: total,
                used_bytes: used,
            });
        }

        let (boot_used_bytes, boot_total_bytes) = boot_disk_stats(&disks_out);

        Stats {
            cpu_short: hw.cpu_short.clone(),
            gpu_short: hw.gpu_short.clone(),
            ram_short: hw.ram_short.clone(),
            storage_short: hw.storage_short.clone(),
            cpu_percent,
            ram_used_bytes,
            ram_total_bytes,
            gpu_load_percent: gpu_load_percent(),
            boot_used_bytes,
            boot_total_bytes,
            disks: disks_out,
        }
    }
}

#[tauri::command]
fn get_stats(state: State<'_, Mutex<Collector>>) -> Stats {
    state.lock().expect("collector poisoned").sample()
}

#[tauri::command]
fn set_click_through(app: AppHandle, enabled: bool) -> Result<(), String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "main window missing".to_string())?;
    win.set_ignore_cursor_events(enabled)
        .map_err(|e| e.to_string())
}

fn toggle_main_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.is_visible().map(|vis| {
            if vis {
                let _ = w.hide();
            } else {
                let _ = w.show();
            }
        });
    }
}

fn register_toggle_hotkey(app: &AppHandle, hotkey: &str) -> Result<(), String> {
    let gs = app.global_shortcut();
    gs.unregister_all().map_err(|e| e.to_string())?;
    let hotkey = hotkey.trim().to_string();
    if hotkey.is_empty() {
        return Ok(());
    }
    gs.on_shortcut(hotkey.as_str(), move |app, _shortcut, e| {
        if e.state == ShortcutState::Pressed {
            toggle_main_window(app);
        }
    })
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_settings(app: AppHandle) -> settings::AppSettings {
    settings::load(&app)
}

#[tauri::command]
fn save_settings(app: AppHandle, s: settings::AppSettings) -> Result<(), String> {
    settings::save(&app, &s)?;
    register_toggle_hotkey(&app, &s.toggle_hotkey)?;
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_ignore_cursor_events(s.click_through);
    }
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(Mutex::new(Collector::new()))
        .setup(|app| {
            let handle = app.handle().clone();
            let s = settings::load(&handle);
            register_toggle_hotkey(&handle, &s.toggle_hotkey).map_err(|e| e.to_string())?;
            if let Some(win) = handle.get_webview_window("main") {
                let _ = win.set_ignore_cursor_events(s.click_through);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_stats,
            set_click_through,
            get_settings,
            save_settings
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
