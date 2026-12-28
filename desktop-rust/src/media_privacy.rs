use crate::events::{AppEvent, EventBus};
use crate::models::MediaPrivacyStatus;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

#[derive(Clone)]
pub struct MediaPrivacyMonitor {
    latest: Arc<Mutex<MediaPrivacyStatus>>,
}

impl MediaPrivacyMonitor {
    pub fn new() -> Self {
        Self {
            latest: Arc::new(Mutex::new(read_media_privacy_status())),
        }
    }

    pub fn current(&self) -> MediaPrivacyStatus {
        self.latest.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn start(&self, events: EventBus, stop_flag: Arc<AtomicBool>) {
        let monitor = self.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_millis(450));
            if stop_flag.load(Ordering::SeqCst) {
                break;
            }
            let next = read_media_privacy_status();
            let changed = {
                let mut guard = match monitor.latest.lock() {
                    Ok(g) => g,
                    Err(_) => continue,
                };
                if *guard != next {
                    *guard = next.clone();
                    true
                } else {
                    false
                }
            };
            if changed {
                events.emit(AppEvent::MediaPrivacyChanged(next));
            }
        });
    }

    pub fn toggle_mic_mute(&self, events: &EventBus) -> Result<MediaPrivacyStatus, String> {
        let current = self.current();
        set_system_mic_mute(!current.mic_muted)?;
        let next = read_media_privacy_status();
        if let Ok(mut guard) = self.latest.lock() {
            *guard = next.clone();
        }
        events.emit(AppEvent::MediaPrivacyChanged(next.clone()));
        Ok(next)
    }
}

pub fn format_consent_app_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "Aplikasi".to_string();
    }
    if trimmed.contains('#') {
        let tail = trimmed.rsplit('#').next().unwrap_or(trimmed);
        let stem = tail
            .strip_suffix(".exe")
            .or_else(|| tail.strip_suffix(".EXE"))
            .unwrap_or(tail);
        if stem.is_empty() {
            "Desktop App".to_string()
        } else {
            stem.to_string()
        }
    } else {
        let before_underscore = trimmed.split('_').next().unwrap_or(trimmed);
        let short = before_underscore.rsplit('.').next().unwrap_or(before_underscore);
        if short.is_empty() {
            trimmed.to_string()
        } else {
            short.to_string()
        }
    }
}

pub fn read_media_privacy_status() -> MediaPrivacyStatus {
    #[cfg(windows)]
    {
        let mut mic_apps = scan_active_consent_apps("microphone");
        for sess_app in query_active_mic_session_apps() {
            if !mic_apps.iter().any(|existing| existing.eq_ignore_ascii_case(&sess_app)) {
                mic_apps.push(sess_app);
            }
        }

        let mut camera_apps = scan_active_consent_apps("webcam");
        if camera_apps.is_empty() && is_any_camera_hardware_active_d0() {
            camera_apps.push("Kamera Preview".to_string());
        }

        let (has_mic_device, mic_muted) = query_system_mic_mute();
        MediaPrivacyStatus {
            mic_active: !mic_apps.is_empty(),
            mic_muted,
            has_mic_device,
            mic_apps,
            camera_active: !camera_apps.is_empty(),
            camera_apps,
        }
    }
    #[cfg(not(windows))]
    {
        MediaPrivacyStatus::default()
    }
}

#[cfg(windows)]
fn set_system_mic_mute(muted: bool) -> Result<(), String> {
    use windows::Win32::Foundation::BOOL;
    unsafe {
        let _com = ComScope::init();
        let endpoint = open_capture_endpoint_volume()
            .ok_or_else(|| "Perangkat mikrofon default tidak ditemukan.".to_string())?;
        endpoint
            .SetMute(BOOL::from(muted), std::ptr::null())
            .map_err(|e| format!("Gagal mengubah mute mikrofon: {e}"))?;
        Ok(())
    }
}

#[cfg(not(windows))]
fn set_system_mic_mute(_muted: bool) -> Result<(), String> {
    Err("Kontrol mute mikrofon hanya didukung pada Windows.".into())
}

#[cfg(windows)]
struct ComScope {
    should_uninit: bool,
}

#[cfg(windows)]
impl ComScope {
    unsafe fn init() -> Self {
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        Self {
            should_uninit: hr.is_ok(),
        }
    }
}

#[cfg(windows)]
impl Drop for ComScope {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe {
                windows::Win32::System::Com::CoUninitialize();
            }
        }
    }
}

#[cfg(windows)]
struct RegKeyGuard(windows::Win32::System::Registry::HKEY);

#[cfg(windows)]
impl Drop for RegKeyGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = windows::Win32::System::Registry::RegCloseKey(self.0);
            }
        }
    }
}

#[cfg(windows)]
unsafe fn open_capture_endpoint_volume(
) -> Option<windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume> {
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eCapture, eCommunications, eMultimedia, IMMDeviceEnumerator, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};

    let enumerator: IMMDeviceEnumerator =
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
    let device = enumerator
        .GetDefaultAudioEndpoint(eCapture, eCommunications)
        .or_else(|_| enumerator.GetDefaultAudioEndpoint(eCapture, eMultimedia))
        .ok()?;
    device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()
}

#[cfg(windows)]
fn query_system_mic_mute() -> (bool, bool) {
    unsafe {
        let _com = ComScope::init();
        let Some(endpoint) = open_capture_endpoint_volume() else {
            return (false, false);
        };
        match endpoint.GetMute() {
            Ok(b) => (true, b.as_bool()),
            Err(_) => (true, false),
        }
    }
}

#[cfg(windows)]
fn query_active_mic_session_apps() -> Vec<String> {
    use windows::core::Interface;
    use windows::Win32::Media::Audio::{
        eCapture, eCommunications, eMultimedia, AudioSessionStateActive, IAudioSessionControl2,
        IAudioSessionManager2, IMMDeviceEnumerator, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let mut out = Vec::new();
    unsafe {
        let _com = ComScope::init();
        let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return out;
        };

        for role in [eCommunications, eMultimedia] {
            let Ok(device) = enumerator.GetDefaultAudioEndpoint(eCapture, role) else {
                continue;
            };
            let Ok(mgr) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                continue;
            };
            let Ok(sessions) = mgr.GetSessionEnumerator() else {
                continue;
            };
            let Ok(count) = sessions.GetCount() else {
                continue;
            };
            for idx in 0..count {
                let Ok(ctrl) = sessions.GetSession(idx) else {
                    continue;
                };
                if ctrl.GetState().ok() != Some(AudioSessionStateActive) {
                    continue;
                }
                let label = if let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() {
                    if let Ok(pid) = ctrl2.GetProcessId() {
                        process_stem_from_pid(pid, OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_NAME_WIN32)
                            .unwrap_or_else(|| "Mikrofon Aktif".to_string())
                    } else {
                        "Mikrofon Aktif".to_string()
                    }
                } else {
                    "Mikrofon Aktif".to_string()
                };
                if !out.iter().any(|x: &String| x.eq_ignore_ascii_case(&label)) {
                    out.push(label);
                }
            }
        }
    }
    out
}

#[cfg(windows)]
unsafe fn process_stem_from_pid(
    pid: u32,
    open_proc: unsafe fn(
        windows::Win32::System::Threading::PROCESS_ACCESS_RIGHTS,
        bool,
        u32,
    ) -> windows::core::Result<windows::Win32::Foundation::HANDLE>,
    query_name: unsafe fn(
        windows::Win32::Foundation::HANDLE,
        windows::Win32::System::Threading::PROCESS_NAME_FORMAT,
        windows::core::PWSTR,
        *mut u32,
    ) -> windows::core::Result<()>,
    access: windows::Win32::System::Threading::PROCESS_ACCESS_RIGHTS,
    fmt: windows::Win32::System::Threading::PROCESS_NAME_FORMAT,
) -> Option<String> {
    if pid == 0 {
        return None;
    }
    let handle = open_proc(access, false, pid).ok()?;
    let mut buf = [0u16; 512];
    let mut len = buf.len() as u32;
    let ok = query_name(handle, fmt, windows::core::PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
    let _ = windows::Win32::Foundation::CloseHandle(handle);
    if !ok {
        return None;
    }
    let full = String::from_utf16_lossy(&buf[..len as usize]);
    let file = full.rsplit(['\\', '/']).next().unwrap_or(&full);
    let stem = file
        .strip_suffix(".exe")
        .or_else(|| file.strip_suffix(".EXE"))
        .unwrap_or(file)
        .trim();
    if stem.is_empty() {
        None
    } else {
        Some(stem.to_string())
    }
}

#[cfg(windows)]
fn is_any_camera_hardware_active_d0() -> bool {
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
        SetupDiGetDevicePropertyW, DIGCF_PRESENT, GUID_DEVCLASS_CAMERA, SP_DEVINFO_DATA,
    };
    use windows::Win32::Devices::Properties::{DEVPKEY_Device_PowerData, DEVPROPTYPE};

    unsafe {
        let Ok(dev_info) = SetupDiGetClassDevsW(Some(&GUID_DEVCLASS_CAMERA), None, None, DIGCF_PRESENT)
        else {
            return false;
        };
        if dev_info.is_invalid() {
            return false;
        }

        let mut active = false;
        let mut idx = 0u32;
        loop {
            let mut dev_data = SP_DEVINFO_DATA {
                cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
                ..Default::default()
            };
            if SetupDiEnumDeviceInfo(dev_info, idx, &mut dev_data).is_err() {
                break;
            }
            idx += 1;

            let mut prop_type = DEVPROPTYPE::default();
            let mut buf = [0u8; 64];
            if SetupDiGetDevicePropertyW(
                dev_info,
                &dev_data,
                &DEVPKEY_Device_PowerData,
                &mut prop_type,
                Some(&mut buf),
                None,
                0,
            )
            .is_ok()
            {
                // CM_POWER_DATA.PD_MostRecentPowerState sits at offset 4..8: 1 == PowerDeviceD0 (ON)
                let power_state = u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]);
                if power_state == 1 {
                    active = true;
                    break;
                }
            }
        }

        let _ = SetupDiDestroyDeviceInfoList(dev_info);
        active
    }
}

#[cfg(windows)]
fn scan_active_consent_apps(capability: &str) -> Vec<String> {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    let mut active = Vec::new();
    let packaged_path = format!(
        "Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\{capability}"
    );
    let non_packaged_path = format!("{packaged_path}\\NonPackaged");

    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        collect_active_from_subkeys(root, &packaged_path, &mut active);
        collect_active_from_subkeys(root, &non_packaged_path, &mut active);
    }
    active
}

#[cfg(windows)]
fn collect_active_from_subkeys(
    root: windows::Win32::System::Registry::HKEY,
    subpath: &str,
    out: &mut Vec<String>,
) {
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{RegEnumKeyExW, RegOpenKeyExW, HKEY, KEY_READ};

    let wide_path: Vec<u16> = subpath.encode_utf16().chain(std::iter::once(0)).collect();
    let mut parent = HKEY::default();
    let res = unsafe {
        RegOpenKeyExW(
            root,
            PCWSTR(wide_path.as_ptr()),
            0,
            KEY_READ,
            &mut parent,
        )
    };
    if res != ERROR_SUCCESS {
        return;
    }
    let parent_guard = RegKeyGuard(parent);

    let mut idx: u32 = 0;
    loop {
        let mut name_buf = [0u16; 512];
        let mut name_len = name_buf.len() as u32;
        let enum_res = unsafe {
            RegEnumKeyExW(
                parent_guard.0,
                idx,
                PWSTR(name_buf.as_mut_ptr()),
                &mut name_len,
                None,
                PWSTR::null(),
                None,
                None,
            )
        };
        if enum_res != ERROR_SUCCESS {
            break;
        }
        idx += 1;

        let name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
        if name.eq_ignore_ascii_case("NonPackaged") {
            continue;
        }

        let wide_child: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        let mut child = HKEY::default();
        let open_child = unsafe {
            RegOpenKeyExW(
                parent_guard.0,
                PCWSTR(wide_child.as_ptr()),
                0,
                KEY_READ,
                &mut child,
            )
        };
        if open_child != ERROR_SUCCESS {
            continue;
        }
        let child_guard = RegKeyGuard(child);

        let start = read_reg_u64(child_guard.0, "LastUsedTimeStart").unwrap_or(0);
        let stop = read_reg_u64(child_guard.0, "LastUsedTimeStop").unwrap_or(0);
        if start > 0 && (stop == 0 || start > stop) {
            let pretty = format_consent_app_name(&name);
            if !out.contains(&pretty) {
                out.push(pretty);
            }
        }
    }
}

#[cfg(windows)]
fn read_reg_u64(hkey: windows::Win32::System::Registry::HKEY, value_name: &str) -> Option<u64> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{RegQueryValueExW, REG_QWORD, REG_VALUE_TYPE};

    let wide_name: Vec<u16> = value_name.encode_utf16().chain(std::iter::once(0)).collect();
    let mut val_type = REG_VALUE_TYPE::default();
    let mut data = [0u8; 8];
    let mut size = data.len() as u32;
    let res = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(wide_name.as_ptr()),
            None,
            Some(&mut val_type),
            Some(data.as_mut_ptr()),
            Some(&mut size),
        )
    };
    if res == ERROR_SUCCESS && val_type == REG_QWORD && size == 8 {
        Some(u64::from_le_bytes(data))
    } else {
        None
    }
}
