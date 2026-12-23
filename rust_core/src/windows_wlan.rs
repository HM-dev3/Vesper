use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use anyhow::{bail, Context, Result};
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, HANDLE};
use windows_sys::Win32::NetworkManagement::WiFi::{
    wlan_interface_state_connected, wlan_intf_opcode_background_scan_enabled,
    wlan_intf_opcode_media_streaming_mode, WlanCloseHandle, WlanEnumInterfaces, WlanFreeMemory,
    WlanOpenHandle, WlanQueryInterface, WlanSetInterface, WLAN_INTERFACE_INFO,
    WLAN_INTERFACE_INFO_LIST,
};

#[link(name = "winmm")]
extern "system" {
    fn timeBeginPeriod(uperiod: u32) -> u32;
    fn timeEndPeriod(uperiod: u32) -> u32;
}

static TIMER_ENGAGED: AtomicBool = AtomicBool::new(false);

fn engage_timer() {
    if !TIMER_ENGAGED.swap(true, Ordering::SeqCst) {
        unsafe {
            timeBeginPeriod(1);
        }
    }
}

fn disengage_timer() {
    if TIMER_ENGAGED.swap(false, Ordering::SeqCst) {
        unsafe {
            timeEndPeriod(1);
        }
    }
}

#[derive(Debug, Clone)]
pub struct WlanOptimizationStatus {
    pub supported: bool,
    pub active: bool,
    pub adapter: Option<String>,
    pub media_streaming: Option<bool>,
    pub background_scan: Option<bool>,
    pub ethernet_only: bool,
    pub message: String,
}

struct Engaged {
    handle: usize,
    guid: GUID,
    adapter: String,
    media_prior: Option<bool>,
    scan_prior: Option<bool>,
    marker_path: std::path::PathBuf,
}

static ENGAGED: Mutex<Option<Engaged>> = Mutex::new(None);

fn wide_to_string(raw: &[u16]) -> String {
    let len = raw.iter().position(|ch| *ch == 0).unwrap_or(raw.len());
    String::from_utf16_lossy(&raw[..len])
}

fn open_handle() -> Result<HANDLE> {
    let mut negotiated: u32 = 0;
    let mut handle: HANDLE = std::ptr::null_mut();
    let code = unsafe { WlanOpenHandle(2, std::ptr::null(), &mut negotiated, &mut handle) };
    if code != ERROR_SUCCESS || handle.is_null() {
        bail!("WlanOpenHandle failed (error {code})");
    }
    Ok(handle)
}

fn interfaces(handle: HANDLE) -> Result<Vec<WLAN_INTERFACE_INFO>> {
    let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
    let code = unsafe { WlanEnumInterfaces(handle, std::ptr::null(), &mut list) };
    if code != ERROR_SUCCESS || list.is_null() {
        bail!("WlanEnumInterfaces failed (error {code})");
    }
    let mut items = Vec::new();
    unsafe {
        let count = (*list).dwNumberOfItems as usize;
        let base = (*list).InterfaceInfo.as_ptr();
        for index in 0..count {
            items.push(std::ptr::read(base.add(index)));
        }
        WlanFreeMemory(list as *const _);
    }
    Ok(items)
}

fn set_opcode(handle: HANDLE, guid: &GUID, opcode: i32, value: bool) -> Result<()> {
    let data: u32 = u32::from(value);
    let code = unsafe {
        WlanSetInterface(
            handle,
            guid,
            opcode,
            4,
            &data as *const u32 as *const core::ffi::c_void,
            std::ptr::null(),
        )
    };
    if code != ERROR_SUCCESS {
        bail!("WlanSetInterface(opcode {opcode}) failed (error {code})");
    }
    Ok(())
}

fn query_opcode(handle: HANDLE, guid: &GUID, opcode: i32) -> Result<bool> {
    let mut size: u32 = 0;
    let mut data: *mut core::ffi::c_void = std::ptr::null_mut();
    let mut value_type: i32 = 0;
    let code = unsafe {
        WlanQueryInterface(
            handle,
            guid,
            opcode,
            std::ptr::null(),
            &mut size,
            &mut data,
            &mut value_type,
        )
    };
    if code != ERROR_SUCCESS || data.is_null() || size < 4 {
        bail!("WlanQueryInterface(opcode {opcode}) failed (error {code})");
    }
    let value = unsafe { *(data as *const u32) } != 0;
    unsafe { WlanFreeMemory(data) };
    Ok(value)
}

fn first_connected(handle: HANDLE) -> Result<Option<WLAN_INTERFACE_INFO>> {
    let all = interfaces(handle)?;
    Ok(all
        .into_iter()
        .find(|info| info.isState == wlan_interface_state_connected))
}

fn marker_path() -> Result<std::path::PathBuf> {
    if let Ok(dir) = crate::runtime::data_dir() {
        return Ok(dir.join("wlan_journal.json"));
    }
    let base = std::env::var("LOCALAPPDATA").context("LOCALAPPDATA is not set")?;
    Ok(std::path::PathBuf::from(base)
        .join("Vesper")
        .join("wlan_journal.json"))
}

fn write_marker(adapter: &str) -> Option<std::path::PathBuf> {
    let path = marker_path().ok()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).ok()?;
    }
    let body = format!(
        "{{\"engaged\":true,\"adapter\":\"{}\"}}",
        adapter.replace('"', "")
    );
    std::fs::write(&path, body).ok()?;
    Some(path)
}

fn clear_marker(path: &std::path::Path) {
    let _ = std::fs::remove_file(path);
}

pub fn status() -> WlanOptimizationStatus {
    if let Ok(guard) = ENGAGED.lock() {
        if let Some(engaged) = guard.as_ref() {
            let handle = engaged.handle as HANDLE;
            let media =
                query_opcode(handle, &engaged.guid, wlan_intf_opcode_media_streaming_mode).ok();
            let scan = query_opcode(
                handle,
                &engaged.guid,
                wlan_intf_opcode_background_scan_enabled,
            )
            .ok();
            return WlanOptimizationStatus {
                supported: true,
                active: true,
                adapter: Some(engaged.adapter.clone()),
                media_streaming: media,
                background_scan: scan,
                ethernet_only: false,
                message: "Win32 WLAN low-latency opcodes are engaged".into(),
            };
        }
    }
    match open_handle() {
        Ok(handle) => {
            let connected = first_connected(handle);
            let outcome = match connected {
                Ok(Some(info)) => {
                    let media = query_opcode(
                        handle,
                        &info.InterfaceGuid,
                        wlan_intf_opcode_media_streaming_mode,
                    )
                    .ok();
                    let scan = query_opcode(
                        handle,
                        &info.InterfaceGuid,
                        wlan_intf_opcode_background_scan_enabled,
                    )
                    .ok();
                    WlanOptimizationStatus {
                        supported: true,
                        active: false,
                        adapter: Some(wide_to_string(&info.strInterfaceDescription)),
                        media_streaming: media,
                        background_scan: scan,
                        ethernet_only: false,
                        message: "Wi-Fi adapter detected; the low-latency engine is idle".into(),
                    }
                }
                Ok(None) => WlanOptimizationStatus {
                    supported: true,
                    active: false,
                    adapter: None,
                    media_streaming: None,
                    background_scan: None,
                    ethernet_only: true,
                    message: "No connected Wi-Fi adapter; Ethernet direct low-latency path".into(),
                },
                Err(error) => WlanOptimizationStatus {
                    supported: false,
                    active: false,
                    adapter: None,
                    media_streaming: None,
                    background_scan: None,
                    ethernet_only: false,
                    message: format!("WLAN enumeration failed: {error:#}"),
                },
            };
            unsafe { WlanCloseHandle(handle, std::ptr::null()) };
            outcome
        }
        Err(error) => WlanOptimizationStatus {
            supported: false,
            active: false,
            adapter: None,
            media_streaming: None,
            background_scan: None,
            ethernet_only: false,
            message: format!("WLAN API unavailable: {error:#}"),
        },
    }
}

pub fn engage() -> Result<WlanOptimizationStatus> {
    engage_timer();
    {
        let guard = ENGAGED
            .lock()
            .map_err(|_| anyhow::anyhow!("WLAN lock poisoned"))?;
        if guard.is_some() {
            drop(guard);
            return Ok(status());
        }
    }
    let handle = match open_handle().context("opening the WLAN client handle") {
        Ok(handle) => handle,
        Err(_) => {
            return Ok(WlanOptimizationStatus {
                supported: false,
                active: false,
                adapter: None,
                media_streaming: None,
                background_scan: None,
                ethernet_only: false,
                message: "1 ms high-precision timer engaged; WLAN API unavailable".into(),
            });
        }
    };
    let Some(info) = first_connected(handle)? else {
        unsafe { WlanCloseHandle(handle, std::ptr::null()) };
        return Ok(WlanOptimizationStatus {
            supported: true,
            active: false,
            adapter: None,
            media_streaming: None,
            background_scan: None,
            ethernet_only: true,
            message: "Ethernet low-latency 1 ms timer active; no Wi-Fi adapter connected".into(),
        });
    };
    let adapter = wide_to_string(&info.strInterfaceDescription);
    let media_prior = query_opcode(
        handle,
        &info.InterfaceGuid,
        wlan_intf_opcode_media_streaming_mode,
    )
    .ok();
    let scan_prior = query_opcode(
        handle,
        &info.InterfaceGuid,
        wlan_intf_opcode_background_scan_enabled,
    )
    .ok();
    if let Err(error) = set_opcode(
        handle,
        &info.InterfaceGuid,
        wlan_intf_opcode_media_streaming_mode,
        true,
    ) {
        unsafe { WlanCloseHandle(handle, std::ptr::null()) };
        return Err(error.context("engaging Wi-Fi media streaming mode"));
    }
    if let Err(error) = set_opcode(
        handle,
        &info.InterfaceGuid,
        wlan_intf_opcode_background_scan_enabled,
        false,
    ) {
        let _ = set_opcode(
            handle,
            &info.InterfaceGuid,
            wlan_intf_opcode_media_streaming_mode,
            media_prior.unwrap_or(false),
        );
        unsafe { WlanCloseHandle(handle, std::ptr::null()) };
        return Err(error.context("disabling Wi-Fi background scans"));
    }
    let media = query_opcode(
        handle,
        &info.InterfaceGuid,
        wlan_intf_opcode_media_streaming_mode,
    )
    .ok();
    let scan = query_opcode(
        handle,
        &info.InterfaceGuid,
        wlan_intf_opcode_background_scan_enabled,
    )
    .ok();
    if media != Some(true) || scan != Some(false) {
        let _ = set_opcode(
            handle,
            &info.InterfaceGuid,
            wlan_intf_opcode_media_streaming_mode,
            media_prior.unwrap_or(false),
        );
        let _ = set_opcode(
            handle,
            &info.InterfaceGuid,
            wlan_intf_opcode_background_scan_enabled,
            scan_prior.unwrap_or(true),
        );
        unsafe { WlanCloseHandle(handle, std::ptr::null()) };
        bail!(
            "Wi-Fi driver did not confirm the low-latency opcodes (media={media:?}, scan={scan:?})"
        );
    }
    let marker = write_marker(&adapter);
    let mut guard = ENGAGED
        .lock()
        .map_err(|_| anyhow::anyhow!("WLAN lock poisoned"))?;
    *guard = Some(Engaged {
        handle: handle as usize,
        guid: info.InterfaceGuid,
        adapter: adapter.clone(),
        media_prior,
        scan_prior,
        marker_path: marker.unwrap_or_default(),
    });
    Ok(WlanOptimizationStatus {
        supported: true,
        active: true,
        adapter: Some(adapter),
        media_streaming: media,
        background_scan: scan,
        ethernet_only: false,
        message: "Wi-Fi anti-spike opcodes verified by WlanQueryInterface".into(),
    })
}

pub fn disengage() -> WlanOptimizationStatus {
    disengage_timer();
    let taken = ENGAGED.lock().ok().and_then(|mut guard| guard.take());
    match taken {
        Some(engaged) => {
            let handle = engaged.handle as HANDLE;
            let _ = set_opcode(
                handle,
                &engaged.guid,
                wlan_intf_opcode_background_scan_enabled,
                engaged.scan_prior.unwrap_or(true),
            );
            let _ = set_opcode(
                handle,
                &engaged.guid,
                wlan_intf_opcode_media_streaming_mode,
                engaged.media_prior.unwrap_or(false),
            );
            unsafe { WlanCloseHandle(handle, std::ptr::null()) };
            if !engaged.marker_path.as_os_str().is_empty() {
                clear_marker(&engaged.marker_path);
            }
        }
        None => {
            let marker_present = marker_path().map(|path| path.exists()).unwrap_or(false);
            if marker_present {
                restore_after_crash();
            }
        }
    }
    status()
}

pub fn restore_after_crash() {
    let Ok(path) = marker_path() else {
        return;
    };
    if !path.exists() {
        return;
    }
    if let Ok(handle) = open_handle() {
        if let Ok(Some(info)) = first_connected(handle) {
            let _ = set_opcode(
                handle,
                &info.InterfaceGuid,
                wlan_intf_opcode_background_scan_enabled,
                true,
            );
            let _ = set_opcode(
                handle,
                &info.InterfaceGuid,
                wlan_intf_opcode_media_streaming_mode,
                false,
            );
        }
        unsafe { WlanCloseHandle(handle, std::ptr::null()) };
    }
    clear_marker(&path);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_reports_honestly_without_crashing() {
        let status = status();
        assert!(status.message.len() > 0);
        if status.ethernet_only {
            assert!(!status.active);
        }
    }
}
