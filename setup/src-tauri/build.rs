fn main() {
    let payload = std::env::var("DOKI_PAYLOAD").unwrap_or_else(|_| "C:/t/aurum/release/aurum-app.exe".into());
    println!("cargo:rerun-if-env-changed=DOKI_PAYLOAD");
    println!("cargo:rerun-if-changed={payload}");
    let payload = match std::fs::canonicalize(&payload) {
        Ok(p) if p.is_file() => p.display().to_string(),
        _ => panic!("aurum-app.exe not found: build the main app first (build-installer.ps1)"),
    };
    let lower = payload.to_lowercase();
    if lower.contains(r"\debug\") || lower.contains("/debug/") {
        panic!("{payload} bir debug derlemesi: release aurum-app.exe gerekli (build-installer.ps1)");
    }
    println!("cargo:rustc-env=DOKI_PAYLOAD_PATH={payload}");
    // The app's version is shown and registered, so the UI and the setup file name always agree.
    let conf = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/src-tauri/tauri.conf.json");
    println!("cargo:rerun-if-changed={}", conf.display());
    let conf: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&conf).expect("could not read app tauri.conf.json")).expect("app tauri.conf.json is invalid");
    let version = conf["version"].as_str().expect("no version in app tauri.conf.json");
    println!("cargo:rustc-env=DOKI_APP_VERSION={version}");
    tauri_build::build()
}
