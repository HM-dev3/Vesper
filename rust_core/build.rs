use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

const MASK: [u8; 8] = [0x5c, 0x93, 0x21, 0xfe, 0x08, 0xb7, 0x6a, 0xd1];

fn main() {
    println!("cargo:rerun-if-env-changed=VESPER_ANDROID_CERT_SHA256");
    println!("cargo:rerun-if-env-changed=VESPER_REQUIRE_CERT_PIN");
    println!("cargo:rerun-if-env-changed=VESPER_DEV_UPDATE_ORIGIN");
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let raw = env::var("VESPER_ANDROID_CERT_SHA256").unwrap_or_default();
    let digest = raw.trim().to_ascii_lowercase();
    let valid = digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit());
    let require_pin = env::var("VESPER_REQUIRE_CERT_PIN").as_deref() == Ok("1")
        || (env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android")
            && env::var("PROFILE").as_deref() == Ok("release"));
    if require_pin && !valid {
        panic!("VESPER_ANDROID_CERT_SHA256 must be set to a 64-hex SHA-256 digest for Android release builds");
    }
    let mut code = String::new();
    if valid {
        code.push_str("pub const CERT_PIN_PRESENT: bool = true;\n");
        code.push_str("pub const CERT_PIN_MASK: [u8; 8] = [");
        code.push_str(
            &MASK
                .iter()
                .map(|byte| format!("0x{byte:02x}, "))
                .collect::<String>(),
        );
        code.push_str("];\n");
        let _ = write!(code, "pub const CERT_PIN_DATA: [u8; {}] = [", digest.len());
        code.push_str(
            &digest
                .bytes()
                .enumerate()
                .map(|(index, byte)| format!("0x{:02x}, ", byte ^ MASK[index % MASK.len()]))
                .collect::<String>(),
        );
        code.push_str("];\n");
    } else {
        code.push_str("pub const CERT_PIN_PRESENT: bool = false;\n");
        code.push_str("pub const CERT_PIN_MASK: [u8; 8] = [0u8; 8];\n");
        code.push_str("pub const CERT_PIN_DATA: [u8; 0] = [];\n");
    }
    fs::write(out_dir.join("cert_pin.rs"), code).expect("writing cert pin");
    let dev_origin = env::var("VESPER_DEV_UPDATE_ORIGIN").as_deref() == Ok("1");
    let flags = format!("pub const DEV_ORIGIN_ALLOWED: bool = {dev_origin};\n");
    fs::write(out_dir.join("build_flags.rs"), flags).expect("writing build flags");
}
