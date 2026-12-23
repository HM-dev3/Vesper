use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use anyhow::{anyhow, bail, Context, Result};
use base64::Engine as _;
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};

pub const SECRET_SERVICE: &str = "com.vesper.vpn";
pub const WARP_DEVICE_KEY: &str = "warp-device-v1";

pub trait SecretStore: Send + Sync {
    fn get(&self, key: &str) -> Result<Option<String>>;
    fn set(&self, key: &str, value: &str) -> Result<()>;
    fn delete(&self, key: &str) -> Result<()>;
    fn backend(&self) -> &'static str;
}

pub fn open_secret_store(_data_dir: &Path) -> Result<std::sync::Arc<dyn SecretStore>> {
    #[cfg(target_os = "windows")]
    {
        return Ok(std::sync::Arc::new(WindowsCredentialStore::new(
            SECRET_SERVICE,
        )));
    }
    #[cfg(target_os = "macos")]
    {
        return Ok(std::sync::Arc::new(KeychainStore::new(SECRET_SERVICE)));
    }
    #[cfg(target_os = "android")]
    {
        return Ok(std::sync::Arc::new(AndroidKeystoreStore::open(
            &_data_dir.join("secrets.keystore"),
        )?));
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "android")))]
    {
        Ok(std::sync::Arc::new(VaultStore::open(
            &_data_dir.join("secrets.vault"),
        )?))
    }
}

#[derive(Debug, Default)]
pub struct MemorySecretStore {
    values: Mutex<BTreeMap<String, String>>,
}

impl SecretStore for MemorySecretStore {
    fn get(&self, key: &str) -> Result<Option<String>> {
        Ok(self.values.lock().unwrap().get(key).cloned())
    }

    fn set(&self, key: &str, value: &str) -> Result<()> {
        self.values
            .lock()
            .unwrap()
            .insert(key.to_string(), value.to_string());
        Ok(())
    }

    fn delete(&self, key: &str) -> Result<()> {
        self.values.lock().unwrap().remove(key);
        Ok(())
    }

    fn backend(&self) -> &'static str {
        "memory"
    }
}

#[cfg(windows)]
pub struct WindowsCredentialStore {
    service: String,
}

#[cfg(windows)]
impl WindowsCredentialStore {
    pub fn new(service: &str) -> Self {
        Self {
            service: service.to_string(),
        }
    }

    fn target(&self, key: &str) -> Vec<u16> {
        format!("{}/{}", self.service, key)
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect()
    }
}

#[cfg(windows)]
impl SecretStore for WindowsCredentialStore {
    fn get(&self, key: &str) -> Result<Option<String>> {
        use windows_sys::Win32::Foundation::{GetLastError, ERROR_NOT_FOUND};
        use windows_sys::Win32::Security::Credentials::{
            CredFree, CredReadW, CREDENTIALW, CRED_TYPE_GENERIC,
        };

        let target = self.target(key);
        let mut credential: *mut CREDENTIALW = std::ptr::null_mut();
        let ok = unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut credential) };
        if ok == 0 {
            let code = unsafe { GetLastError() };
            if code == ERROR_NOT_FOUND {
                return Ok(None);
            }
            bail!("Windows Credential Manager read failed with error {code}");
        }
        if credential.is_null() {
            bail!("Windows Credential Manager returned no credential");
        }
        let result = unsafe {
            let credential_ref = &*credential;
            let bytes = std::slice::from_raw_parts(
                credential_ref.CredentialBlob,
                credential_ref.CredentialBlobSize as usize,
            );
            String::from_utf8(bytes.to_vec()).context("stored credential is not UTF-8")
        };
        unsafe { CredFree(credential as *const std::ffi::c_void) };
        result.map(Some)
    }

    fn set(&self, key: &str, value: &str) -> Result<()> {
        use windows_sys::Win32::Foundation::GetLastError;
        use windows_sys::Win32::Security::Credentials::{
            CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
        };

        if value.len() > 2500 {
            bail!("credential payload exceeds the Windows generic credential size limit");
        }
        let mut target = self.target(key);
        let mut username: Vec<u16> = "vesper".encode_utf16().chain(std::iter::once(0)).collect();
        let mut blob = value.as_bytes().to_vec();
        let mut credential: CREDENTIALW = unsafe { std::mem::zeroed() };
        credential.Type = CRED_TYPE_GENERIC;
        credential.TargetName = target.as_mut_ptr();
        credential.CredentialBlobSize = blob.len() as u32;
        credential.CredentialBlob = blob.as_mut_ptr();
        credential.Persist = CRED_PERSIST_LOCAL_MACHINE;
        credential.UserName = username.as_mut_ptr();
        let ok = unsafe { CredWriteW(&credential, 0) };
        if ok == 0 {
            let code = unsafe { GetLastError() };
            bail!("Windows Credential Manager write failed with error {code}");
        }
        Ok(())
    }

    fn delete(&self, key: &str) -> Result<()> {
        use windows_sys::Win32::Foundation::{GetLastError, ERROR_NOT_FOUND};
        use windows_sys::Win32::Security::Credentials::{CredDeleteW, CRED_TYPE_GENERIC};

        let target = self.target(key);
        let ok = unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) };
        if ok == 0 {
            let code = unsafe { GetLastError() };
            if code != ERROR_NOT_FOUND {
                bail!("Windows Credential Manager delete failed with error {code}");
            }
        }
        Ok(())
    }

    fn backend(&self) -> &'static str {
        "windows-credential-manager"
    }
}

#[cfg(target_os = "macos")]
pub struct KeychainStore {
    service: String,
}

#[cfg(target_os = "macos")]
impl KeychainStore {
    pub fn new(service: &str) -> Self {
        Self {
            service: service.to_string(),
        }
    }
}

#[cfg(target_os = "macos")]
impl SecretStore for KeychainStore {
    fn get(&self, key: &str) -> Result<Option<String>> {
        match security_framework::passwords::get_generic_password(&self.service, key) {
            Ok(bytes) => Ok(Some(
                String::from_utf8(bytes).context("keychain secret is not UTF-8")?,
            )),
            Err(error) if error.code() == -25300 => Ok(None),
            Err(error) => bail!("macOS Keychain read failed: {error}"),
        }
    }

    fn set(&self, key: &str, value: &str) -> Result<()> {
        security_framework::passwords::set_generic_password(&self.service, key, value.as_bytes())
            .map_err(|error| anyhow!("macOS Keychain write failed: {error}"))
    }

    fn delete(&self, key: &str) -> Result<()> {
        match security_framework::passwords::delete_generic_password(&self.service, key) {
            Ok(()) => Ok(()),
            Err(error) if error.code() == -25300 => Ok(()),
            Err(error) => bail!("macOS Keychain delete failed: {error}"),
        }
    }

    fn backend(&self) -> &'static str {
        "macos-keychain"
    }
}

#[cfg(target_os = "android")]
pub struct AndroidKeystoreStore {
    path: PathBuf,
}

#[cfg(target_os = "android")]
impl AndroidKeystoreStore {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating secret dir {}", parent.display()))?;
        }
        Ok(Self {
            path: path.to_path_buf(),
        })
    }

    fn read_map(&self) -> Result<BTreeMap<String, String>> {
        if !self.path.exists() {
            return Ok(BTreeMap::new());
        }
        let payload = std::fs::read(&self.path)
            .with_context(|| format!("reading {}", self.path.display()))?;
        let plaintext = android_keystore::unseal(&payload)
            .context("Android Keystore could not decrypt the secret vault")?;
        serde_json::from_slice(&plaintext).context("Android secret vault is malformed")
    }

    fn write_map(&self, map: &BTreeMap<String, String>) -> Result<()> {
        let plaintext = serde_json::to_vec(map)?;
        let sealed = android_keystore::seal(&plaintext)?;
        write_private(&self.path, &sealed)
    }
}

#[cfg(target_os = "android")]
impl SecretStore for AndroidKeystoreStore {
    fn get(&self, key: &str) -> Result<Option<String>> {
        Ok(self.read_map()?.remove(key))
    }

    fn set(&self, key: &str, value: &str) -> Result<()> {
        let mut map = self.read_map()?;
        map.insert(key.to_string(), value.to_string());
        self.write_map(&map)
    }

    fn delete(&self, key: &str) -> Result<()> {
        let mut map = self.read_map()?;
        map.remove(key);
        self.write_map(&map)
    }

    fn backend(&self) -> &'static str {
        "android-keystore-aes-gcm"
    }
}

#[cfg(target_os = "android")]
mod android_keystore {
    use std::sync::OnceLock;

    use anyhow::{anyhow, bail, Context, Result};
    use jni::objects::{GlobalRef, JByteArray, JClass, JObject, JStaticMethodID, JValueOwned};
    use jni::signature::ReturnType;
    use jni::sys::{jvalue, JNI_VERSION_1_6};
    use jni::{JNIEnv, JavaVM};

    const SEAL_SIGNATURE: &str = "([B)[B";
    const UNSEAL_SIGNATURE: &str = "([B)[B";

    struct Bridge {
        vm: JavaVM,
        class: GlobalRef,
        seal: JStaticMethodID,
        unseal: JStaticMethodID,
    }

    static BRIDGE: OnceLock<Bridge> = OnceLock::new();

    #[no_mangle]
    pub extern "system" fn Java_com_vesper_vesper_VesperKeystore_nativeConfigure(
        mut env: JNIEnv,
        class: JClass,
    ) {
        let result = (|| -> Result<()> {
            let vm = env.get_java_vm().context("capturing the Java VM")?;
            let class = env
                .new_global_ref(class)
                .context("holding the Keystore class")?;
            let seal = env
                .get_static_method_id(&class, "seal", SEAL_SIGNATURE)
                .context("resolving Keystore.seal")?;
            let unseal = env
                .get_static_method_id(&class, "unseal", UNSEAL_SIGNATURE)
                .context("resolving Keystore.unseal")?;
            let _ = BRIDGE.set(Bridge {
                vm,
                class,
                seal,
                unseal,
            });
            Ok(())
        })();
        if let Err(error) = result {
            let _ = env.exception_clear();
            let _ = env.throw_new(
                "java/lang/IllegalStateException",
                format!("Vesper Keystore bridge failed: {error:#}"),
            );
        }
    }

    #[no_mangle]
    pub extern "system" fn JNI_OnLoad(vm: JavaVM, _reserved: *mut std::ffi::c_void) -> i32 {
        crate::integrity_android::adopt_vm(vm);
        JNI_VERSION_1_6
    }

    fn invoke(method: fn(&Bridge) -> JStaticMethodID, payload: &[u8]) -> Result<Vec<u8>> {
        let bridge = BRIDGE
            .get()
            .context("Android Keystore bridge is not configured")?;
        let mut env = bridge
            .vm
            .attach_current_thread()
            .context("attaching the Keystore caller to the JVM")?;
        let input = env
            .byte_array_from_slice(payload)
            .context("allocating Keystore input")?;
        let local_class = env
            .new_local_ref(bridge.class.as_obj())
            .context("referencing the Keystore class")?;
        let class = JClass::from(local_class);
        let args = [jvalue { l: input.as_raw() }];
        let result = unsafe {
            env.call_static_method_unchecked(&class, method(bridge), ReturnType::Array, &args)
        };
        let result = match result {
            Ok(value) => value,
            Err(error) => {
                if env.exception_check().unwrap_or(false) {
                    let _ = env.exception_describe();
                    let _ = env.exception_clear();
                }
                return Err(anyhow!("Android Keystore call failed: {error}"));
            }
        };
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_describe();
            let _ = env.exception_clear();
            bail!("Android Keystore rejected the request");
        }
        let object = match result {
            JValueOwned::Object(object) => object,
            _ => bail!("Android Keystore returned an invalid result"),
        };
        if object.is_null() {
            bail!("Android Keystore returned no ciphertext");
        }
        let array = JByteArray::from(object);
        env.convert_byte_array(&array)
            .context("copying Keystore output")
    }

    pub fn seal(plaintext: &[u8]) -> Result<Vec<u8>> {
        invoke(|bridge| bridge.seal, plaintext)
    }

    pub fn unseal(payload: &[u8]) -> Result<Vec<u8>> {
        invoke(|bridge| bridge.unseal, payload)
    }

    #[allow(dead_code)]
    fn _assert_object(_: JObject) {}
}

#[derive(Serialize, Deserialize)]
struct VaultEnvelope {
    version: u8,
    nonce: String,
    ciphertext: String,
}

pub struct VaultStore {
    vault_path: PathBuf,
    key_path: PathBuf,
    key: [u8; 32],
}

impl VaultStore {
    pub fn open(vault_path: &Path) -> Result<Self> {
        let key_path = vault_path.with_extension("key");
        if let Some(parent) = vault_path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating secret dir {}", parent.display()))?;
        }
        let key = if key_path.exists() {
            let raw = std::fs::read(&key_path)
                .with_context(|| format!("reading vault key {}", key_path.display()))?;
            raw.as_slice()
                .try_into()
                .map_err(|_| anyhow!("vault key must be exactly 32 bytes"))?
        } else {
            let mut key = [0u8; 32];
            OsRng.fill_bytes(&mut key);
            write_private(&key_path, &key)?;
            key
        };
        Ok(Self {
            vault_path: vault_path.to_path_buf(),
            key_path,
            key,
        })
    }

    fn read_map(&self) -> Result<BTreeMap<String, String>> {
        if !self.vault_path.exists() {
            return Ok(BTreeMap::new());
        }
        let raw = std::fs::read(&self.vault_path)
            .with_context(|| format!("reading {}", self.vault_path.display()))?;
        let envelope: VaultEnvelope = serde_json::from_slice(&raw)
            .with_context(|| format!("parsing {}", self.vault_path.display()))?;
        if envelope.version != 1 {
            bail!("unsupported secret vault version {}", envelope.version);
        }
        let nonce = base64::engine::general_purpose::STANDARD
            .decode(envelope.nonce)
            .context("vault nonce is not base64")?;
        let ciphertext = base64::engine::general_purpose::STANDARD
            .decode(envelope.ciphertext)
            .context("vault ciphertext is not base64")?;
        if nonce.len() != 12 {
            bail!("vault nonce has invalid length");
        }
        let cipher = Aes256Gcm::new_from_slice(&self.key).expect("32-byte key");
        let plaintext = cipher
            .decrypt(Nonce::from_slice(&nonce), ciphertext.as_ref())
            .map_err(|_| anyhow!("vault decryption failed"))?;
        serde_json::from_slice(&plaintext).context("vault plaintext is malformed")
    }

    fn write_map(&self, map: &BTreeMap<String, String>) -> Result<()> {
        let plaintext = serde_json::to_vec(map)?;
        let cipher = Aes256Gcm::new_from_slice(&self.key).expect("32-byte key");
        let mut nonce_bytes = [0u8; 12];
        OsRng.fill_bytes(&mut nonce_bytes);
        let ciphertext = cipher
            .encrypt(Nonce::from_slice(&nonce_bytes), plaintext.as_ref())
            .map_err(|_| anyhow!("vault encryption failed"))?;
        let envelope = VaultEnvelope {
            version: 1,
            nonce: base64::engine::general_purpose::STANDARD.encode(nonce_bytes),
            ciphertext: base64::engine::general_purpose::STANDARD.encode(ciphertext),
        };
        write_private(&self.vault_path, &serde_json::to_vec(&envelope)?)
    }

    pub fn key_path(&self) -> &Path {
        &self.key_path
    }
}

fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.create(true).write(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(path)
        .with_context(|| format!("opening {}", path.display()))?;
    file.write_all(bytes)
        .with_context(|| format!("writing {}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

impl SecretStore for VaultStore {
    fn get(&self, key: &str) -> Result<Option<String>> {
        Ok(self.read_map()?.remove(key))
    }

    fn set(&self, key: &str, value: &str) -> Result<()> {
        let mut map = self.read_map()?;
        map.insert(key.to_string(), value.to_string());
        self.write_map(&map)
    }

    fn delete(&self, key: &str) -> Result<()> {
        let mut map = self.read_map()?;
        map.remove(key);
        self.write_map(&map)
    }

    fn backend(&self) -> &'static str {
        "encrypted-local-vault"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vault_round_trip_hides_plaintext() {
        let dir = tempfile::tempdir().unwrap();
        let store = VaultStore::open(&dir.path().join("secrets.vault")).unwrap();
        assert_eq!(store.backend(), "encrypted-local-vault");
        assert!(store.get("warp").unwrap().is_none());
        store
            .set("warp", r#"{"private_key":"SUPER-SECRET-KEY"}"#)
            .unwrap();
        assert_eq!(
            store.get("warp").unwrap().as_deref(),
            Some(r#"{"private_key":"SUPER-SECRET-KEY"}"#)
        );
        let raw = std::fs::read(dir.path().join("secrets.vault")).unwrap();
        assert!(!String::from_utf8_lossy(&raw).contains("SUPER-SECRET-KEY"));
        store.delete("warp").unwrap();
        assert!(store.get("warp").unwrap().is_none());
    }

    #[test]
    fn memory_store_behaves_like_a_secret_store() {
        let store = MemorySecretStore::default();
        store.set("a", "b").unwrap();
        assert_eq!(store.get("a").unwrap().as_deref(), Some("b"));
        store.delete("a").unwrap();
        assert!(store.get("a").unwrap().is_none());
    }
}
