use crate::rawaccel::apply_with_writer;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveTarget {
    LeagueOfLegends,
    Cs2,
    Desktop,
    Other(String),
}

impl ActiveTarget {
    pub fn label_ru(&self) -> String {
        match self {
            ActiveTarget::LeagueOfLegends => "League of Legends".to_string(),
            ActiveTarget::Cs2 => "Counter-Strike 2".to_string(),
            ActiveTarget::Desktop => "Рабочий стол (Windows)".to_string(),
            ActiveTarget::Other(name) => format!("Другое ({name})"),
        }
    }

    pub fn from_process_name(proc_name: &str) -> Self {
        let lower = proc_name.to_ascii_lowercase();
        if lower == "league of legends.exe" || lower == "leagueclientux.exe" {
            ActiveTarget::LeagueOfLegends
        } else if lower == "cs2.exe" || lower == "cs2" {
            ActiveTarget::Cs2
        } else if lower.is_empty() || lower == "explorer.exe" {
            ActiveTarget::Desktop
        } else {
            ActiveTarget::Other(proc_name.to_string())
        }
    }
}

#[derive(Debug, Clone)]
pub struct WatcherConfig {
    pub writer_exe: PathBuf,
    pub lol_profile_json: PathBuf,
    pub default_profile_json: PathBuf,
    pub poll_interval_ms: u64,
}

#[derive(Debug, Clone)]
pub struct WatcherStatus {
    pub running: bool,
    pub active_process: String,
    pub active_target: ActiveTarget,
    pub last_applied_profile: Option<String>,
    pub last_error: Option<String>,
}

impl Default for WatcherStatus {
    fn default() -> Self {
        Self {
            running: false,
            active_process: "—".to_string(),
            active_target: ActiveTarget::Desktop,
            last_applied_profile: None,
            last_error: None,
        }
    }
}

pub struct ProcessWatcher {
    running: Arc<AtomicBool>,
    status: Arc<Mutex<WatcherStatus>>,
    simulated_process: Arc<Mutex<String>>,
    handle: Option<JoinHandle<()>>,
}

impl Default for ProcessWatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl ProcessWatcher {
    pub fn new() -> Self {
        Self {
            running: Arc::new(AtomicBool::new(false)),
            status: Arc::new(Mutex::new(WatcherStatus::default())),
            simulated_process: Arc::new(Mutex::new("explorer.exe".to_string())),
            handle: None,
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn status(&self) -> WatcherStatus {
        self.status.lock().unwrap().clone()
    }

    /// Sets the simulated foreground process name on non-Windows hosts for testing.
    pub fn set_simulated_process(&self, proc_name: impl Into<String>) {
        *self.simulated_process.lock().unwrap() = proc_name.into();
    }

    pub fn start(&mut self, cfg: WatcherConfig) {
        self.stop();
        self.running.store(true, Ordering::SeqCst);
        {
            let mut st = self.status.lock().unwrap();
            st.running = true;
            st.last_error = None;
        }

        let running = Arc::clone(&self.running);
        let status = Arc::clone(&self.status);
        let simulated = Arc::clone(&self.simulated_process);
        let interval = Duration::from_millis(cfg.poll_interval_ms.max(100));

        self.handle = Some(thread::spawn(move || {
            let mut last_applied_key: Option<&'static str> = None;

            while running.load(Ordering::SeqCst) {
                let proc_name = foreground_process_name(&simulated);
                let target = ActiveTarget::from_process_name(&proc_name);

                let (profile_key, profile_path) = match target {
                    ActiveTarget::LeagueOfLegends => ("lol", &cfg.lol_profile_json),
                    _ => ("default", &cfg.default_profile_json),
                };

                let mut apply_err = None;
                let mut applied_label = None;

                if last_applied_key != Some(profile_key) {
                    match apply_with_writer(&cfg.writer_exe, profile_path) {
                        Ok(msg) => {
                            last_applied_key = Some(profile_key);
                            applied_label = Some(msg);
                        }
                        Err(e) => {
                            apply_err = Some(e.to_string());
                        }
                    }
                }

                if let Ok(mut st) = status.lock() {
                    st.running = true;
                    st.active_process = proc_name;
                    st.active_target = target;
                    if let Some(lbl) = applied_label {
                        st.last_applied_profile = Some(lbl);
                        st.last_error = None;
                    }
                    if let Some(err) = apply_err {
                        st.last_error = Some(err);
                    }
                }

                thread::sleep(interval);
            }

            if let Ok(mut st) = status.lock() {
                st.running = false;
            }
        }));
    }

    pub fn stop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        if let Ok(mut st) = self.status.lock() {
            st.running = false;
        }
    }
}

impl Drop for ProcessWatcher {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(target_os = "windows")]
fn foreground_process_name(_simulated: &Arc<Mutex<String>>) -> String {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };

    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return String::new();
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return String::new();
        }
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return String::new();
        }
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(handle);
        if ok == 0 {
            return String::new();
        }
        let full = OsString::from_wide(&buf[..len as usize]);
        PathBuf::from(full)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default()
    }
}

#[cfg(not(target_os = "windows"))]
fn foreground_process_name(simulated: &Arc<Mutex<String>>) -> String {
    simulated.lock().unwrap().clone()
}
