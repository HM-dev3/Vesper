use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use anyhow::{anyhow, Context, Result};
use jni::objects::{GlobalRef, JClass, JObject, JString, JValue};
use jni::sys::{jboolean, jint, jlong, jstring, JNI_FALSE, JNI_TRUE};
use jni::{JNIEnv, JavaVM};
use serde::Deserialize;
use tokio::sync::watch;

use dns_core::tun_engine::runtime::run_tun;
use dns_core::{BlockMode, CustomResolver, DnsEngine, EngineConfig, SocketProtector};

struct EngineHandle {
    stop: watch::Sender<bool>,
    join: Option<std::thread::JoinHandle<()>>,
    engine: Arc<DnsEngine>,
    runtime: tokio::runtime::Handle,
    data_dir: PathBuf,
}

static ENGINE: OnceLock<Mutex<Option<EngineHandle>>> = OnceLock::new();

fn engine_slot() -> &'static Mutex<Option<EngineHandle>> {
    ENGINE.get_or_init(|| Mutex::new(None))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NativeConfig {
    resolver_id: String,
    #[serde(default)]
    custom: Option<NativeCustom>,
    #[serde(default = "default_block_mode")]
    block_mode: String,
    #[serde(default)]
    allow: Vec<String>,
    #[serde(default)]
    block: Vec<String>,
    #[serde(default = "default_cache")]
    cache_capacity: usize,
    #[serde(default = "default_grace")]
    stale_grace_secs: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NativeCustom {
    protocol: String,
    hostname: String,
    endpoint: String,
    #[serde(default)]
    bootstrap_v4: Vec<String>,
    #[serde(default)]
    bootstrap_v6: Vec<String>,
}

fn default_block_mode() -> String {
    "zero".into()
}

fn default_cache() -> usize {
    4096
}

fn default_grace() -> u64 {
    600
}

struct JniProtector {
    vm: JavaVM,
    object: GlobalRef,
}

impl JniProtector {
    fn new(env: &mut JNIEnv, object: &JObject) -> Result<Self> {
        let vm = env.get_java_vm().context("capturing the Java VM")?;
        let object = env
            .new_global_ref(object)
            .context("holding the DNS socket protector")?;
        Ok(Self { vm, object })
    }

    fn call(&self, method: &str, fd: i32) -> bool {
        let Ok(mut env) = self.vm.attach_current_thread() else {
            return false;
        };
        let result = env.call_method(&self.object, method, "(I)Z", &[JValue::Int(fd)]);
        match result {
            Ok(value) => value.z().unwrap_or(false),
            Err(_) => {
                let _ = env.exception_clear();
                false
            }
        }
    }
}

impl SocketProtector for JniProtector {
    fn protect(&self, fd: i32) -> bool {
        self.call("protect", fd)
    }

    fn bind(&self, fd: i32) -> bool {
        self.call("bind", fd)
    }
}

#[no_mangle]
pub extern "system" fn Java_com_vesper_vesper_DnsShieldNative_nativeStart(
    #[allow(unused_mut)] mut env: JNIEnv,
    _class: JClass,
    fd: jint,
    config: JString,
    data_dir: JString,
    protector: JObject,
) -> jstring {
    match start(&mut env, fd, &config, &data_dir, &protector) {
        Ok(result) => env
            .new_string(result)
            .map(|value| value.into_raw())
            .unwrap_or(std::ptr::null_mut()),
        Err(error) => {
            unsafe {
                libc::close(fd);
            }
            let _ = env.throw_new(
                "java/lang/IllegalStateException",
                format!("DNS Shield start failed: {error:#}"),
            );
            std::ptr::null_mut()
        }
    }
}

fn start(
    env: &mut JNIEnv,
    fd: jint,
    config: &JString,
    data_dir: &JString,
    protector: &JObject,
) -> Result<String> {
    let config: String = env.get_string(config).context("reading DNS config")?.into();
    let data_dir: String = env
        .get_string(data_dir)
        .context("reading DNS data directory")?
        .into();
    crate::integrity::gate_dir_check(&data_dir, "dns")?;
    let config: NativeConfig = serde_json::from_str(&config).context("parsing DNS config")?;
    let protector = Arc::new(JniProtector::new(env, protector)?);
    stop_engine();

    let directory = PathBuf::from(data_dir);
    let data_dir_for_handle = directory.clone();
    let custom = config.custom.map(|custom| CustomResolver {
        id: "custom".into(),
        name: "Custom resolver".into(),
        protocol: custom.protocol,
        hostname: custom.hostname,
        endpoint: custom.endpoint,
        bootstrap_v4: custom.bootstrap_v4,
        bootstrap_v6: custom.bootstrap_v6,
    });
    let engine_config = EngineConfig {
        resolver_id: config.resolver_id,
        custom,
        block_mode: BlockMode::parse(&config.block_mode),
        allow: config.allow,
        block: config.block,
        cache_capacity: config.cache_capacity,
        stale_grace_secs: config.stale_grace_secs,
        data_dir: Some(directory),
    };
    let (ready_tx, ready_rx) =
        std::sync::mpsc::channel::<Result<(Arc<DnsEngine>, tokio::runtime::Handle)>>();
    let (stop_tx, stop_rx) = watch::channel(false);
    let join = std::thread::Builder::new()
        .name("vesper-dns".into())
        .spawn(move || {
            #[cfg(target_os = "android")]
            unsafe {
                libc::setpriority(libc::PRIO_PROCESS, 0, -4);
            }
            let runtime = match tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    let _ = ready_tx.send(Err(anyhow!("building DNS runtime: {error}")));
                    return;
                }
            };
            let engine = match DnsEngine::new(engine_config, protector) {
                Ok(engine) => engine,
                Err(error) => {
                    let _ = ready_tx.send(Err(error));
                    return;
                }
            };
            let runtime_handle = runtime.handle().clone();
            if ready_tx.send(Ok((engine.clone(), runtime_handle))).is_err() {
                return;
            }
            if let Err(error) = runtime.block_on(run_tun(fd, engine, stop_rx)) {
                let _ = error;
            }
        })
        .context("spawning the DNS engine thread")?;

    match ready_rx.recv_timeout(std::time::Duration::from_secs(10)) {
        Ok(Ok((engine, runtime))) => {
            let resolver = engine.resolver_label().to_string();
            let target = engine.resolver();
            let transport = if target.doq.is_some() {
                "DoQ"
            } else if target.doh.is_some() {
                "DoH"
            } else if target.dot.is_some() {
                "DoT"
            } else {
                "UDP"
            };
            let result = serde_json::json!({
                "ok": true,
                "resolver": resolver,
                "transport": transport,
            });
            *engine_slot().lock().expect("DNS engine lock") = Some(EngineHandle {
                stop: stop_tx,
                join: Some(join),
                engine,
                runtime,
                data_dir: data_dir_for_handle,
            });
            Ok(result.to_string())
        }
        Ok(Err(error)) => Err(error),
        Err(error) => Err(anyhow!("DNS engine did not initialize: {error}")),
    }
}

#[no_mangle]
pub extern "system" fn Java_com_vesper_vesper_DnsShieldNative_nativeStop(
    _env: JNIEnv,
    _class: JClass,
) {
    stop_engine();
}

fn stop_engine() {
    let handle = engine_slot().lock().ok().and_then(|mut slot| slot.take());
    if let Some(mut handle) = handle {
        eprintln!("vesper-dns: stop requested");
        let _ = handle.stop.send(true);
        let _ = handle.join.take();
        eprintln!("vesper-dns: stop detached");
    }
}

#[no_mangle]
pub extern "system" fn Java_com_vesper_vesper_DnsShieldNative_nativeSnapshot(
    #[allow(unused_mut)] mut env: JNIEnv,
    _class: JClass,
    since_seq: jlong,
) -> jstring {
    let payload = {
        let slot = engine_slot().lock().expect("DNS engine lock");
        match slot.as_ref() {
            Some(handle) => {
                let mut value = serde_json::to_value(
                    handle
                        .engine
                        .telemetry()
                        .snapshot(since_seq.max(0) as u64, 200),
                )
                .unwrap_or(serde_json::json!({}));
                let filter = handle.engine.filter_snapshot();
                let stats = filter.stats();
                if let Some(object) = value.as_object_mut() {
                    object.insert("filterRules".into(), serde_json::json!(stats.rules));
                    object.insert("filterNodes".into(), serde_json::json!(stats.nodes));
                    object.insert("filterEdges".into(), serde_json::json!(stats.edges));
                    object.insert(
                        "filterLabelBytes".into(),
                        serde_json::json!(stats.label_bytes),
                    );
                    object.insert(
                        "filterBytes".into(),
                        serde_json::json!(filter.approximate_bytes()),
                    );
                    let gaming = handle.engine.gaming_status();
                    object.insert("gamingEnabled".into(), serde_json::json!(gaming.enabled));
                    object.insert(
                        "gamingResolver".into(),
                        serde_json::json!(gaming.pinned_resolver),
                    );
                    object.insert("gamingJitterMs".into(), serde_json::json!(gaming.jitter_ms));
                    object.insert(
                        "gamingPrewarmed".into(),
                        serde_json::json!(gaming.prewarmed_domains),
                    );
                    object.insert(
                        "gamingCacheHitUs".into(),
                        serde_json::json!(gaming.cache_hit_us),
                    );
                }
                value.to_string()
            }
            None => "{\"phase\":\"disconnected\",\"events\":[]}".into(),
        }
    };
    env.new_string(payload)
        .map(|value| value.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_com_vesper_vesper_DnsShieldNative_nativeReloadFilter(
    #[allow(unused_mut)] mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    let payload = {
        let slot = engine_slot().lock().expect("DNS engine lock");
        match slot.as_ref() {
            Some(handle) => {
                let path = handle.data_dir.join("filters").join("filter_active.vft");
                match handle.engine.reload_filter(&path) {
                    Ok(reload) => serde_json::json!({
                        "ok": true,
                        "rules": reload.rules,
                        "nodes": reload.nodes,
                        "edges": reload.edges,
                        "filterBytes": reload.bytes,
                        "fileBytes": reload.file_bytes,
                        "loadMs": reload.load_ms
                    })
                    .to_string(),
                    Err(error) => serde_json::json!({
                        "ok": false,
                        "error": format!("{error:#}")
                    })
                    .to_string(),
                }
            }
            None => "{\"ok\":false,\"error\":\"engine is not running\"}".into(),
        }
    };
    env.new_string(payload)
        .map(|value| value.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_com_vesper_vesper_DnsShieldNative_nativeClearOverrides(
    #[allow(unused_mut)] mut env: JNIEnv,
    _class: JClass,
) -> jboolean {
    let slot = engine_slot().lock().expect("DNS engine lock");
    let Some(handle) = slot.as_ref() else {
        return JNI_FALSE;
    };
    match handle.engine.clear_overrides() {
        Ok(()) => JNI_TRUE,
        Err(error) => {
            let _ = env.throw_new(
                "java/lang/IllegalStateException",
                format!("DNS override clear failed: {error:#}"),
            );
            JNI_FALSE
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_com_vesper_vesper_DnsShieldNative_nativeApplyOverride(
    #[allow(unused_mut)] mut env: JNIEnv,
    _class: JClass,
    domain: JString,
    allow: jboolean,
) -> jboolean {
    let domain: String = match env.get_string(&domain) {
        Ok(value) => value.into(),
        Err(_) => return JNI_FALSE,
    };
    let slot = engine_slot().lock().expect("DNS engine lock");
    let Some(handle) = slot.as_ref() else {
        return JNI_FALSE;
    };
    match handle.engine.apply_override(&domain, allow == JNI_TRUE) {
        Ok(()) => JNI_TRUE,
        Err(error) => {
            let _ = env.throw_new(
                "java/lang/IllegalStateException",
                format!("DNS override failed: {error:#}"),
            );
            JNI_FALSE
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_com_vesper_vesper_DnsShieldNative_nativeRemoveOverride(
    #[allow(unused_mut)] mut env: JNIEnv,
    _class: JClass,
    domain: JString,
) -> jboolean {
    let domain: String = match env.get_string(&domain) {
        Ok(value) => value.into(),
        Err(_) => return JNI_FALSE,
    };
    let slot = engine_slot().lock().expect("DNS engine lock");
    let Some(handle) = slot.as_ref() else {
        return JNI_FALSE;
    };
    match handle.engine.remove_override(&domain) {
        Ok(()) => JNI_TRUE,
        Err(error) => {
            let _ = env.throw_new(
                "java/lang/IllegalStateException",
                format!("DNS override removal failed: {error:#}"),
            );
            JNI_FALSE
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_com_vesper_vesper_DnsShieldNative_nativeTelemetry(
    #[allow(unused_mut)] mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    let payload = {
        let slot = engine_slot().lock().expect("DNS engine lock");
        match slot.as_ref() {
            Some(handle) => serde_json::to_string(&handle.engine.telemetry().snapshot(0, 0))
                .unwrap_or_else(|_| "{}".into()),
            None => "{}".into(),
        }
    };
    env.new_string(payload)
        .map(|value| value.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_com_vesper_vesper_DnsShieldNative_nativeGamingEnable(
    #[allow(unused_mut)] mut env: JNIEnv,
    _class: JClass,
    resolver_id: JString,
    jitter_ms: jni::sys::jdouble,
) -> jstring {
    let resolver_id: String = match env.get_string(&resolver_id) {
        Ok(value) => value.into(),
        Err(_) => return std::ptr::null_mut(),
    };
    let payload = {
        let slot = engine_slot().lock().expect("DNS engine lock");
        match slot.as_ref() {
            Some(handle) => {
                if let Err(error) =
                    crate::integrity::gate_dir_check(&handle.data_dir.to_string_lossy(), "gaming")
                {
                    serde_json::json!({
                        "enabled": false,
                        "error": error.to_string()
                    })
                    .to_string()
                } else {
                    let target = dns_core::Target::from_id(&resolver_id, None);
                    match target {
                        Some(target) => {
                            let result = handle.runtime.block_on(
                                handle.engine.clone().enable_gaming_fast(target, jitter_ms),
                            );
                            match result {
                                Ok(status) => serde_json::to_string(&status).unwrap_or_default(),
                                Err(error) => serde_json::json!({
                                    "enabled": false,
                                    "error": format!("{error:#}")
                                })
                                .to_string(),
                            }
                        }
                        None => serde_json::json!({
                            "enabled": false,
                            "error": "unknown gaming resolver"
                        })
                        .to_string(),
                    }
                }
            }
            None => "{\"enabled\":false}".into(),
        }
    };
    env.new_string(payload)
        .map(|value| value.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_com_vesper_vesper_DnsShieldNative_nativeGamingDisable(
    #[allow(unused_mut)] mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    let payload = {
        let slot = engine_slot().lock().expect("DNS engine lock");
        match slot.as_ref() {
            Some(handle) => match handle.engine.disable_gaming() {
                Ok(status) => serde_json::to_string(&status).unwrap_or_default(),
                Err(error) => serde_json::json!({
                    "enabled": false,
                    "error": format!("{error:#}")
                })
                .to_string(),
            },
            None => "{\"enabled\":false}".into(),
        }
    };
    env.new_string(payload)
        .map(|value| value.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_com_vesper_vesper_DnsShieldNative_nativeGamingScreen(
    _env: JNIEnv,
    _class: JClass,
    screen_on: jboolean,
) {
    let slot = engine_slot().lock().expect("DNS engine lock");
    if let Some(handle) = slot.as_ref() {
        let _guard = handle.runtime.enter();
        handle.engine.set_gaming_screen(screen_on == JNI_TRUE);
    }
}
