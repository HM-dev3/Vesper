use std::ffi::CString;
use std::sync::OnceLock;

use anyhow::{anyhow, Result};
use jni::objects::{JByteArray, JClass, JObject, JObjectArray, JString, JValue};
use jni::sys::{jint, jlong, jstring, JavaVM as RawJavaVm};
use jni::{JNIEnv, JavaVM};
use sha2::{Digest, Sha256};

use crate::integrity::PlatformCheck;

static VM_CACHE: OnceLock<JavaVM> = OnceLock::new();

pub(crate) fn adopt_vm(vm: JavaVM) {
    let _ = VM_CACHE.set(vm);
}

#[link(name = "log")]
extern "C" {
    fn __android_log_write(
        prio: i32,
        tag: *const std::ffi::c_char,
        text: *const std::ffi::c_char,
    ) -> i32;
}

fn log_reason(message: &str) {
    let Ok(tag) = CString::new("VesperGate") else {
        return;
    };
    let Ok(text) = CString::new(message) else {
        return;
    };
    unsafe {
        __android_log_write(6, tag.as_ptr(), text.as_ptr());
    }
}

include!(concat!(env!("OUT_DIR"), "/cert_pin.rs"));

const GET_SIGNING_CERTIFICATES: jint = 0x0800_0000;
const GET_SIGNATURES: jint = 0x40;
const FLAG_DEBUGGABLE: jint = 0x2;

pub fn check() -> PlatformCheck {
    if !CERT_PIN_PRESENT {
        return PlatformCheck::pass();
    }
    match verify() {
        Ok(()) => PlatformCheck::pass(),
        Err(error) => {
            if cfg!(debug_assertions) {
                log_reason(&format!("platform integrity failed: {error}"));
            }
            PlatformCheck::fail(error.to_string())
        }
    }
}

fn pinned_digest() -> String {
    let payload: &[u8] = std::hint::black_box(CERT_PIN_DATA.as_slice());
    let mask = std::hint::black_box(&CERT_PIN_MASK);
    let bytes: Vec<u8> = payload
        .iter()
        .enumerate()
        .map(|(index, byte)| byte ^ std::hint::black_box(mask[index % mask.len()]))
        .collect();
    String::from_utf8(std::hint::black_box(bytes)).unwrap_or_default()
}

fn verify() -> Result<()> {
    check_tracer()?;
    let vm = java_vm().ok_or_else(|| anyhow!("vm_unavailable"))?;
    let mut env = vm
        .attach_current_thread()
        .map_err(|_| anyhow!("vm_attach_failed"))?;
    check_with_env(&mut env)
}

fn check_tracer() -> Result<()> {
    let status =
        std::fs::read_to_string("/proc/self/status").map_err(|_| anyhow!("proc_status"))?;
    for line in status.lines() {
        if let Some(raw) = line.strip_prefix("TracerPid:") {
            let tracer = raw.trim().parse::<u32>().unwrap_or(0);
            if tracer != 0 {
                return Err(anyhow!("debugger_attached"));
            }
            return Ok(());
        }
    }
    Err(anyhow!("proc_status"))
}

fn java_vm() -> Option<&'static JavaVM> {
    if let Some(vm) = VM_CACHE.get() {
        return Some(vm);
    }
    if let Some(vm) = unsafe { discover_vm() } {
        let _ = VM_CACHE.set(vm);
        return VM_CACHE.get();
    }
    None
}

unsafe fn discover_vm() -> Option<JavaVM> {
    let handle = libc::dlopen(c"libart.so".as_ptr(), libc::RTLD_NOW);
    if handle.is_null() {
        return None;
    }
    let symbol = libc::dlsym(handle, c"JNI_GetCreatedJavaVMs".as_ptr());
    if symbol.is_null() {
        return None;
    }
    type GetVms = unsafe extern "system" fn(*mut *mut RawJavaVm, jint, *mut jint) -> jint;
    let get_vms: GetVms = std::mem::transmute(symbol);
    let mut vm_pointer: *mut RawJavaVm = std::ptr::null_mut();
    let mut count: jint = 0;
    let rc = get_vms(&mut vm_pointer, 1, &mut count);
    if rc != 0 || count == 0 || vm_pointer.is_null() {
        return None;
    }
    JavaVM::from_raw(vm_pointer).ok()
}

fn check_with_env(env: &mut JNIEnv) -> Result<()> {
    let thread_class = env
        .find_class("android/app/ActivityThread")
        .map_err(|_| anyhow!("context_unavailable"))?;
    let application = env
        .call_static_method(
            &thread_class,
            "currentApplication",
            "()Landroid/app/Application;",
            &[],
        )
        .and_then(|value| value.l())
        .map_err(|_| anyhow!("context_unavailable"))?;
    if application.is_null() {
        return Err(anyhow!("context_unavailable"));
    }
    let package_name_raw = env
        .call_method(&application, "getPackageName", "()Ljava/lang/String;", &[])
        .and_then(|value| value.l())
        .map_err(|_| anyhow!("package_unavailable"))?;
    let package_name = JString::from(package_name_raw);
    let package_label = env
        .get_string(&package_name)
        .map_err(|_| anyhow!("package_unavailable"))?
        .to_str()
        .map(|value| value.to_string())
        .unwrap_or_default();
    if package_label != "com.vesper.vesper" {
        return Err(anyhow!("package_mismatch"));
    }
    let application_info = env
        .call_method(
            &application,
            "getApplicationInfo",
            "()Landroid/content/pm/ApplicationInfo;",
            &[],
        )
        .and_then(|value| value.l())
        .map_err(|_| anyhow!("app_info_unavailable"))?;
    let flags = env
        .get_field(&application_info, "flags", "I")
        .and_then(|value| value.i())
        .map_err(|_| anyhow!("app_info_unavailable"))?;
    if flags & FLAG_DEBUGGABLE != 0 {
        return Err(anyhow!("debuggable"));
    }
    let source_dir_raw = env
        .get_field(&application_info, "sourceDir", "Ljava/lang/String;")
        .and_then(|value| value.l())
        .map_err(|_| anyhow!("apk_path_unavailable"))?;
    let source_dir = env
        .get_string(&JString::from(source_dir_raw))
        .map_err(|_| anyhow!("apk_path_unavailable"))?
        .to_str()
        .map(|value| value.to_string())
        .unwrap_or_default();
    if !source_dir.ends_with("base.apk") || !source_dir.contains("/data/") {
        return Err(anyhow!("apk_path_unexpected"));
    }
    let package_manager = env
        .call_method(
            &application,
            "getPackageManager",
            "()Landroid/content/pm/PackageManager;",
            &[],
        )
        .and_then(|value| value.l())
        .map_err(|_| anyhow!("package_manager_unavailable"))?;
    let mut signature = None;
    if let Ok(package_info) = find_package_info(
        env,
        &package_manager,
        &package_name,
        GET_SIGNING_CERTIFICATES,
    ) {
        match signature_from_signing_info(env, &package_info) {
            Ok(bytes) => signature = Some(bytes),
            Err(error) => {
                clear_exception(env);
                if cfg!(debug_assertions) {
                    log_reason(&format!("signing-info query failed: {error}"));
                }
            }
        }
    }
    if signature.is_none() {
        if let Ok(package_info) =
            find_package_info(env, &package_manager, &package_name, GET_SIGNATURES)
        {
            match signature_from_package_info(env, &package_info) {
                Ok(bytes) => signature = Some(bytes),
                Err(error) => {
                    clear_exception(env);
                    if cfg!(debug_assertions) {
                        log_reason(&format!("legacy signature query failed: {error}"));
                    }
                }
            }
        }
    }
    let signature = signature.ok_or_else(|| anyhow!("signature_unavailable"))?;
    let digest = hex::encode(Sha256::digest(&signature));
    if !digest.eq_ignore_ascii_case(pinned_digest().trim()) {
        return Err(anyhow!("certificate_mismatch"));
    }
    Ok(())
}

fn clear_exception(env: &mut JNIEnv) {
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
}

fn find_package_info<'local>(
    env: &mut JNIEnv<'local>,
    package_manager: &JObject<'local>,
    package_name: &JString<'local>,
    flags: jint,
) -> Result<JObject<'local>> {
    let attempt = env.call_method(
        package_manager,
        "getPackageInfo",
        "(Ljava/lang/String;I)Landroid/content/pm/PackageInfo;",
        &[JValue::Object(package_name.as_ref()), JValue::Int(flags)],
    );
    match attempt {
        Ok(value) => match value.l() {
            Ok(object) if !object.is_null() => Ok(object),
            _ => {
                clear_exception(env);
                Err(anyhow!("package_info_unavailable"))
            }
        },
        Err(_) => {
            clear_exception(env);
            Err(anyhow!("package_info_unavailable"))
        }
    }
}

fn signature_from_package_info(env: &mut JNIEnv, package_info: &JObject) -> Result<Vec<u8>> {
    let signatures = env
        .get_field(
            package_info,
            "signatures",
            "[Landroid/content/pm/Signature;",
        )
        .and_then(|value| value.l())
        .map_err(|_| anyhow!("signatures_field_unavailable"))?;
    if signatures.is_null() {
        return Err(anyhow!("signatures_field_null"));
    }
    signature_from_array(env, &signatures)
}

fn signature_from_signing_info(env: &mut JNIEnv, package_info: &JObject) -> Result<Vec<u8>> {
    let signing_info = env
        .get_field(
            package_info,
            "signingInfo",
            "Landroid/content/pm/SigningInfo;",
        )
        .and_then(|value| value.l())
        .map_err(|_| {
            clear_exception(env);
            anyhow!("signing_info_unavailable")
        })?;
    if signing_info.is_null() {
        return Err(anyhow!("signing_info_null"));
    }
    let signers = env
        .call_method(
            &signing_info,
            "getApkContentsSigners",
            "()[Landroid/content/pm/Signature;",
            &[],
        )
        .and_then(|value| value.l())
        .map_err(|_| {
            clear_exception(env);
            anyhow!("signing_signers_unavailable")
        })?;
    if signers.is_null() {
        return Err(anyhow!("signing_signers_null"));
    }
    signature_from_array(env, &signers)
}

fn signature_from_array(env: &mut JNIEnv, signers: &JObject) -> Result<Vec<u8>> {
    let array: &JObjectArray = signers.into();
    let length = env
        .get_array_length(array)
        .map_err(|_| anyhow!("signature_array_length"))?;
    if length != 1 {
        return Err(anyhow!("signature_array_count"));
    }
    let signature = env
        .get_object_array_element(array, 0)
        .map_err(|_| anyhow!("signature_element"))?;
    if signature.is_null() {
        return Err(anyhow!("signature_element_null"));
    }
    let bytes_value = env
        .call_method(&signature, "toByteArray", "()[B", &[])
        .map_err(|_| anyhow!("signature_bytes_call"))?
        .l()
        .map_err(|_| anyhow!("signature_bytes_call"))?;
    let bytes = JByteArray::from(bytes_value);
    env.convert_byte_array(&bytes)
        .map_err(|_| anyhow!("signature_bytes_convert"))
}

#[no_mangle]
pub extern "system" fn Java_com_vesper_vesper_VesperGateNative_nativeGateCheck<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    app_data_dir: JString<'local>,
    version_name: JString<'local>,
    version_code: jlong,
) -> jstring {
    let directory = env
        .get_string(&app_data_dir)
        .ok()
        .and_then(|value| value.to_str().ok().map(|text| text.to_string()))
        .unwrap_or_default();
    let version = env
        .get_string(&version_name)
        .ok()
        .and_then(|value| value.to_str().ok().map(|text| text.to_string()))
        .unwrap_or_default();
    let build = u32::try_from(version_code).ok();
    let payload = match crate::integrity::gate_engine_check(&directory, &version, build) {
        Ok(()) => "{\"ok\":true}".to_string(),
        Err(error) => serde_json::json!({
            "ok": false,
            "message": error.to_string(),
        })
        .to_string(),
    };
    match env.new_string(payload) {
        Ok(value) => value.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}
