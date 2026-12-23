use std::net::Ipv4Addr;
use std::sync::Mutex;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use serde::Deserialize;

use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, HANDLE};
use windows_sys::Win32::NetworkManagement::Ndis::NET_LUID_LH;
use windows_sys::Win32::NetworkManagement::WindowsFilteringPlatform::{
    FwpmEngineClose0, FwpmEngineOpen0, FwpmFilterAdd0, FwpmFilterDeleteById0, FwpmFreeMemory0,
    FwpmGetAppIdFromFileName0, FwpmSubLayerAdd0, FwpmSubLayerDeleteByKey0, FWPM_ACTION0,
    FWPM_ACTION0_0, FWPM_CONDITION_ALE_APP_ID, FWPM_CONDITION_IP_LOCAL_INTERFACE,
    FWPM_CONDITION_IP_LOCAL_PORT, FWPM_CONDITION_IP_PROTOCOL, FWPM_CONDITION_IP_REMOTE_ADDRESS,
    FWPM_DISPLAY_DATA0, FWPM_FILTER0, FWPM_FILTER0_0, FWPM_FILTER_CONDITION0,
    FWPM_LAYER_ALE_AUTH_CONNECT_V4, FWPM_LAYER_ALE_AUTH_CONNECT_V6, FWPM_SESSION0,
    FWPM_SESSION_FLAG_DYNAMIC, FWPM_SUBLAYER0, FWP_ACTION_BLOCK, FWP_ACTION_PERMIT,
    FWP_ACTION_TYPE, FWP_BYTE_BLOB, FWP_BYTE_BLOB_TYPE, FWP_CONDITION_VALUE0,
    FWP_CONDITION_VALUE0_0, FWP_DATA_TYPE, FWP_MATCH_EQUAL, FWP_MATCH_TYPE, FWP_UINT16, FWP_UINT64,
    FWP_UINT8, FWP_V4_ADDR_AND_MASK, FWP_V4_ADDR_MASK, FWP_V6_ADDR_AND_MASK, FWP_V6_ADDR_MASK,
    FWP_VALUE0, FWP_VALUE0_0,
};
use windows_sys::Win32::System::Rpc::RPC_C_AUTHN_WINNT;

use crate::windows_shell;

const RULE_TAG: &str = "VesperKillSwitch";
const SUBLAYER_KEY: GUID = GUID::from_u128(0x7665737065724b53_0000_000000000001);
const PERMIT_LOOPBACK: u64 = 260;
const PERMIT_APP: u64 = 240;
const PERMIT_LAN: u64 = 220;
const PERMIT_DHCP: u64 = 200;
const BLOCK_PHYSICAL: u64 = 100;
const IPPROTO_UDP: u8 = 17;

struct Active {
    engine: usize,
    filter_ids: Vec<u64>,
    physical_adapters: u32,
}

static ACTIVE: Mutex<Option<Active>> = Mutex::new(None);

enum CondKind {
    V4(u32, u32),
    V6([u8; 16], u8),
    Blob(*mut FWP_BYTE_BLOB),
    U64(u64),
    U8(u8),
    U16(u16),
}

struct Condition {
    key: GUID,
    kind: CondKind,
}

impl Condition {
    fn blob(key: GUID, blob: *mut FWP_BYTE_BLOB) -> Self {
        Self {
            key,
            kind: CondKind::Blob(blob),
        }
    }

    fn v4(key: GUID, addr: u32, mask: u32) -> Self {
        Self {
            key,
            kind: CondKind::V4(addr, mask),
        }
    }

    fn v6(key: GUID, addr: [u8; 16], prefix: u8) -> Self {
        Self {
            key,
            kind: CondKind::V6(addr, prefix),
        }
    }

    fn u64(key: GUID, value: u64) -> Self {
        Self {
            key,
            kind: CondKind::U64(value),
        }
    }

    fn u8(key: GUID, value: u8) -> Self {
        Self {
            key,
            kind: CondKind::U8(value),
        }
    }

    fn u16(key: GUID, value: u16) -> Self {
        Self {
            key,
            kind: CondKind::U16(value),
        }
    }
}

pub fn is_active() -> bool {
    ACTIVE.lock().map(|state| state.is_some()).unwrap_or(false)
}

pub fn measured_status() -> (u32, u32) {
    ACTIVE
        .lock()
        .map(|state| {
            state
                .as_ref()
                .map(|active| (active.physical_adapters, active.filter_ids.len() as u32))
                .unwrap_or((0, 0))
        })
        .unwrap_or((0, 0))
}

pub struct KillSwitchInfo {
    pub physical_adapters: u32,
    pub filters: u32,
    pub skipped_adapters: Vec<String>,
}

pub fn apply() -> Result<KillSwitchInfo> {
    if is_active() {
        remove()?;
    }
    let mut engine: HANDLE = std::ptr::null_mut();
    let mut session: FWPM_SESSION0 = unsafe { std::mem::zeroed() };
    session.flags = FWPM_SESSION_FLAG_DYNAMIC;
    let status = unsafe {
        FwpmEngineOpen0(
            std::ptr::null(),
            RPC_C_AUTHN_WINNT,
            std::ptr::null(),
            &session,
            &mut engine,
        )
    };
    if status != ERROR_SUCCESS {
        bail!(
            "opening the Windows Filtering Platform requires Administrator elevation (error {status})"
        );
    }
    match install(engine) {
        Ok((ids, info)) => {
            *ACTIVE
                .lock()
                .map_err(|_| anyhow::anyhow!("kill switch lock poisoned"))? = Some(Active {
                engine: engine as usize,
                filter_ids: ids,
                physical_adapters: info.physical_adapters,
            });
            Ok(info)
        }
        Err(error) => {
            unsafe { FwpmEngineClose0(engine) };
            Err(error)
        }
    }
}

fn install(engine: HANDLE) -> Result<(Vec<u64>, KillSwitchInfo)> {
    unsafe { FwpmSubLayerDeleteByKey0(engine, &SUBLAYER_KEY) };
    let mut name = wide("VesperKillSwitch");
    let sublayer = FWPM_SUBLAYER0 {
        subLayerKey: SUBLAYER_KEY,
        displayData: FWPM_DISPLAY_DATA0 {
            name: name.as_mut_ptr(),
            description: std::ptr::null_mut(),
        },
        flags: 0,
        providerKey: std::ptr::null_mut(),
        providerData: FWP_BYTE_BLOB {
            size: 0,
            data: std::ptr::null_mut(),
        },
        weight: 0x8000,
    };
    let status = unsafe { FwpmSubLayerAdd0(engine, &sublayer, std::ptr::null_mut()) };
    if status != ERROR_SUCCESS {
        bail!("adding the {RULE_TAG} WFP sublayer failed (error {status})");
    }

    let mut ids = Vec::<u64>::new();
    let mut app_ids = AppIds::new()?;

    for (layer, family) in [
        (FWPM_LAYER_ALE_AUTH_CONNECT_V4, AddressFamily::V4),
        (FWPM_LAYER_ALE_AUTH_CONNECT_V6, AddressFamily::V6),
    ] {
        ids.push(add_filter(
            engine,
            layer,
            PERMIT_LOOPBACK,
            FWP_ACTION_PERMIT,
            &mut loopback_conditions(family),
        )?);
        for range in lan_ranges(family) {
            let mut conditions = vec![range];
            ids.push(add_filter(
                engine,
                layer,
                PERMIT_LAN,
                FWP_ACTION_PERMIT,
                &mut conditions,
            )?);
        }
        for blob in app_ids.blobs() {
            let mut conditions = vec![Condition::blob(FWPM_CONDITION_ALE_APP_ID, blob)];
            ids.push(add_filter(
                engine,
                layer,
                PERMIT_APP,
                FWP_ACTION_PERMIT,
                &mut conditions,
            )?);
        }
    }

    let mut dhcp = vec![
        Condition::u8(FWPM_CONDITION_IP_PROTOCOL, IPPROTO_UDP),
        Condition::u16(FWPM_CONDITION_IP_LOCAL_PORT, 68),
    ];
    ids.push(add_filter(
        engine,
        FWPM_LAYER_ALE_AUTH_CONNECT_V4,
        PERMIT_DHCP,
        FWP_ACTION_PERMIT,
        &mut dhcp,
    )?);

    let adapters = physical_interface_luids()?;
    let mut blocked = 0u32;
    let mut skipped = Vec::new();
    for (alias, luid) in adapters {
        let mut accepted = true;
        for layer in [
            FWPM_LAYER_ALE_AUTH_CONNECT_V4,
            FWPM_LAYER_ALE_AUTH_CONNECT_V6,
        ] {
            let mut conditions = vec![Condition::u64(FWPM_CONDITION_IP_LOCAL_INTERFACE, luid)];
            match add_filter(
                engine,
                layer,
                BLOCK_PHYSICAL,
                FWP_ACTION_BLOCK,
                &mut conditions,
            ) {
                Ok(id) => ids.push(id),
                Err(error) => {
                    skipped.push(format!("{alias}: {error:#}"));
                    accepted = false;
                }
            }
        }
        if accepted {
            blocked += 1;
        }
    }
    if blocked == 0 {
        for id in &ids {
            unsafe { FwpmFilterDeleteById0(engine, *id) };
        }
        unsafe { FwpmSubLayerDeleteByKey0(engine, &SUBLAYER_KEY) };
        bail!("no active physical network adapters were found to protect");
    }
    app_ids.free();
    Ok((
        ids.clone(),
        KillSwitchInfo {
            physical_adapters: blocked,
            filters: ids.len() as u32,
            skipped_adapters: skipped,
        },
    ))
}

pub fn remove() -> Result<()> {
    let Some(active) = ACTIVE
        .lock()
        .map_err(|_| anyhow::anyhow!("kill switch lock poisoned"))?
        .take()
    else {
        return Ok(());
    };
    let engine = active.engine as HANDLE;
    for id in &active.filter_ids {
        unsafe { FwpmFilterDeleteById0(engine, *id) };
    }
    unsafe {
        FwpmSubLayerDeleteByKey0(engine, &SUBLAYER_KEY);
        FwpmEngineClose0(engine);
    }
    Ok(())
}

struct AppIds {
    blobs: Vec<*mut FWP_BYTE_BLOB>,
}

impl AppIds {
    fn new() -> Result<Self> {
        let mut blobs = Vec::new();
        for path in [
            crate::engine::engine_binary_path()?,
            std::env::current_exe().context("resolving vesper.exe")?,
        ] {
            let wide = wide(&path.display().to_string());
            let mut blob: *mut FWP_BYTE_BLOB = std::ptr::null_mut();
            let status = unsafe { FwpmGetAppIdFromFileName0(wide.as_ptr(), &mut blob) };
            if status != ERROR_SUCCESS || blob.is_null() {
                bail!("failed to resolve the WFP app id for {}", path.display());
            }
            blobs.push(blob);
        }
        Ok(Self { blobs })
    }

    fn blobs(&self) -> Vec<*mut FWP_BYTE_BLOB> {
        self.blobs.clone()
    }

    fn free(&mut self) {
        for blob in self.blobs.drain(..) {
            let mut raw = blob as *mut std::ffi::c_void;
            unsafe { FwpmFreeMemory0(&mut raw) };
        }
    }
}

impl Drop for AppIds {
    fn drop(&mut self) {
        self.free();
    }
}

#[derive(Clone, Copy)]
enum AddressFamily {
    V4,
    V6,
}

fn loopback_conditions(family: AddressFamily) -> Vec<Condition> {
    vec![match family {
        AddressFamily::V4 => Condition::v4(
            FWPM_CONDITION_IP_REMOTE_ADDRESS,
            v4_addr(Ipv4Addr::new(127, 0, 0, 1)),
            v4_mask(8),
        ),
        AddressFamily::V6 => Condition::v6(
            FWPM_CONDITION_IP_REMOTE_ADDRESS,
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1],
            128,
        ),
    }]
}

fn lan_ranges(family: AddressFamily) -> Vec<Condition> {
    match family {
        AddressFamily::V4 => [
            (Ipv4Addr::new(10, 0, 0, 0), 8),
            (Ipv4Addr::new(172, 16, 0, 0), 12),
            (Ipv4Addr::new(192, 168, 0, 0), 16),
            (Ipv4Addr::new(169, 254, 0, 0), 16),
            (Ipv4Addr::new(224, 0, 0, 0), 4),
            (Ipv4Addr::new(255, 255, 255, 255), 32),
        ]
        .into_iter()
        .map(|(address, prefix)| {
            Condition::v4(
                FWPM_CONDITION_IP_REMOTE_ADDRESS,
                v4_addr(address),
                v4_mask(prefix),
            )
        })
        .collect(),
        AddressFamily::V6 => {
            let link_local = {
                let mut bytes = [0u8; 16];
                bytes[0] = 0xfe;
                bytes[1] = 0x80;
                bytes
            };
            let unique_local = {
                let mut bytes = [0u8; 16];
                bytes[0] = 0xfc;
                bytes
            };
            let multicast = {
                let mut bytes = [0u8; 16];
                bytes[0] = 0xff;
                bytes
            };
            vec![
                Condition::v6(FWPM_CONDITION_IP_REMOTE_ADDRESS, link_local, 10),
                Condition::v6(FWPM_CONDITION_IP_REMOTE_ADDRESS, unique_local, 7),
                Condition::v6(FWPM_CONDITION_IP_REMOTE_ADDRESS, multicast, 8),
            ]
        }
    }
}

fn add_filter(
    engine: HANDLE,
    layer: GUID,
    weight: u64,
    action: FWP_ACTION_TYPE,
    conditions: &mut [Condition],
) -> Result<u64> {
    let mut storage: Vec<Box<dyn std::any::Any>> = Vec::new();
    let mut built = Vec::<FWPM_FILTER_CONDITION0>::with_capacity(conditions.len());
    for condition in conditions.iter() {
        let value = match condition.kind {
            CondKind::V4(addr, mask) => {
                storage.push(Box::new(FWP_V4_ADDR_AND_MASK { addr, mask }));
                let pointer = storage
                    .last_mut()
                    .unwrap()
                    .downcast_mut::<FWP_V4_ADDR_AND_MASK>()
                    .unwrap() as *mut FWP_V4_ADDR_AND_MASK;
                FWP_CONDITION_VALUE0 {
                    r#type: FWP_V4_ADDR_MASK as FWP_DATA_TYPE,
                    Anonymous: FWP_CONDITION_VALUE0_0 {
                        v4AddrMask: pointer,
                    },
                }
            }
            CondKind::V6(addr, prefix) => {
                storage.push(Box::new(FWP_V6_ADDR_AND_MASK {
                    addr,
                    prefixLength: prefix,
                }));
                let pointer = storage
                    .last_mut()
                    .unwrap()
                    .downcast_mut::<FWP_V6_ADDR_AND_MASK>()
                    .unwrap() as *mut FWP_V6_ADDR_AND_MASK;
                FWP_CONDITION_VALUE0 {
                    r#type: FWP_V6_ADDR_MASK as FWP_DATA_TYPE,
                    Anonymous: FWP_CONDITION_VALUE0_0 {
                        v6AddrMask: pointer,
                    },
                }
            }
            CondKind::Blob(blob) => FWP_CONDITION_VALUE0 {
                r#type: FWP_BYTE_BLOB_TYPE as FWP_DATA_TYPE,
                Anonymous: FWP_CONDITION_VALUE0_0 { byteBlob: blob },
            },
            CondKind::U64(value) => {
                storage.push(Box::new(value));
                let pointer =
                    storage.last_mut().unwrap().downcast_mut::<u64>().unwrap() as *mut u64;
                FWP_CONDITION_VALUE0 {
                    r#type: FWP_UINT64 as FWP_DATA_TYPE,
                    Anonymous: FWP_CONDITION_VALUE0_0 { uint64: pointer },
                }
            }
            CondKind::U8(value) => FWP_CONDITION_VALUE0 {
                r#type: FWP_UINT8 as FWP_DATA_TYPE,
                Anonymous: FWP_CONDITION_VALUE0_0 { uint8: value },
            },
            CondKind::U16(value) => FWP_CONDITION_VALUE0 {
                r#type: FWP_UINT16 as FWP_DATA_TYPE,
                Anonymous: FWP_CONDITION_VALUE0_0 { uint16: value },
            },
        };
        built.push(FWPM_FILTER_CONDITION0 {
            fieldKey: condition.key,
            matchType: FWP_MATCH_EQUAL as FWP_MATCH_TYPE,
            conditionValue: value,
        });
    }

    let mut weight_value: Box<u64> = Box::new(weight);
    let mut display = wide(RULE_TAG);
    let filter = FWPM_FILTER0 {
        filterKey: GUID::from_u128(0),
        displayData: FWPM_DISPLAY_DATA0 {
            name: display.as_mut_ptr(),
            description: std::ptr::null_mut(),
        },
        flags: 0,
        providerKey: std::ptr::null_mut(),
        providerData: FWP_BYTE_BLOB {
            size: 0,
            data: std::ptr::null_mut(),
        },
        layerKey: layer,
        subLayerKey: SUBLAYER_KEY,
        weight: FWP_VALUE0 {
            r#type: FWP_UINT64 as FWP_DATA_TYPE,
            Anonymous: FWP_VALUE0_0 {
                uint64: weight_value.as_mut() as *mut u64,
            },
        },
        numFilterConditions: built.len() as u32,
        filterCondition: built.as_mut_ptr(),
        action: FWPM_ACTION0 {
            r#type: action,
            Anonymous: FWPM_ACTION0_0 {
                filterType: GUID::from_u128(0),
            },
        },
        Anonymous: FWPM_FILTER0_0 { rawContext: 0 },
        reserved: std::ptr::null_mut(),
        filterId: 0,
        effectiveWeight: FWP_VALUE0 {
            r#type: FWP_UINT64 as FWP_DATA_TYPE,
            Anonymous: FWP_VALUE0_0 {
                uint64: std::ptr::null_mut(),
            },
        },
    };
    let mut id = 0u64;
    let status = unsafe { FwpmFilterAdd0(engine, &filter, std::ptr::null_mut(), &mut id) };
    if status != ERROR_SUCCESS {
        bail!("adding a {RULE_TAG} WFP filter failed (error {status})");
    }
    Ok(id)
}

#[derive(Deserialize)]
#[serde(untagged)]
enum AliasPayload {
    Many(Vec<String>),
    One(String),
}

fn physical_interface_luids() -> Result<Vec<(String, u64)>> {
    let raw = windows_shell::powershell(
        "ConvertTo-Json -InputObject @(Get-NetAdapter -Physical -ErrorAction Stop | Where-Object { $_.Status -eq 'Up' } | ForEach-Object { $_.Name }) -Compress",
        Duration::from_secs(25),
    )
    .context("enumerating physical network adapters")?;
    let aliases: Vec<String> = match serde_json::from_str::<AliasPayload>(&raw) {
        Ok(AliasPayload::Many(items)) => items,
        Ok(AliasPayload::One(item)) => vec![item],
        Err(_) => Vec::new(),
    };
    let mut result = Vec::new();
    for alias in aliases {
        let wide_alias = wide(&alias);
        let mut luid = NET_LUID_LH { Value: 0 };
        let status = unsafe {
            windows_sys::Win32::NetworkManagement::IpHelper::ConvertInterfaceAliasToLuid(
                wide_alias.as_ptr(),
                &mut luid,
            )
        };
        if status != ERROR_SUCCESS {
            continue;
        }
        let value = unsafe { luid.Value };
        if value != 0 {
            result.push((alias, value));
        }
    }
    Ok(result)
}

fn v4_addr(address: Ipv4Addr) -> u32 {
    u32::from(address)
}

fn v4_mask(prefix: u8) -> u32 {
    let clamped = prefix.min(32);
    if clamped == 0 {
        0
    } else {
        !0u32 << (32 - clamped)
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subnet_masks_are_computed_in_wire_order() {
        assert_eq!(v4_mask(0), 0);
        assert_eq!(v4_mask(8), 0xFF00_0000);
        assert_eq!(v4_mask(16), 0xFFFF_0000);
        assert_eq!(v4_mask(32), 0xFFFF_FFFF);
        assert_eq!(v4_addr(Ipv4Addr::new(127, 0, 0, 1)), 0x7F00_0001);
    }

    #[test]
    fn lan_ranges_cover_private_and_link_local_ipv4() {
        let ranges = lan_ranges(AddressFamily::V4);
        assert!(ranges.len() >= 6);
    }
}
