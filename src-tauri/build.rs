fn main() {
    println!("cargo:rerun-if-changed=icons");
    // Only the optional developer updater embeds an already verified EXE.
    println!("cargo:rustc-check-cfg=cfg(decibeat_update_payload)");
    if std::env::var_os("CARGO_FEATURE_LOCAL_SETUP").is_some() {
        let path =
            std::path::Path::new("../packaging/out/Store-0.5.8-55858e5e/verified/Decibeat.exe");
        println!("cargo:rerun-if-changed={}", path.display());
        if path.is_file() {
            println!("cargo:rustc-cfg=decibeat_update_payload");
        }
    }
    tauri_build::build()
}
