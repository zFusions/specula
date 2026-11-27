fn main() {
    // Touch: force tauri-build to re-emit cfg(dev) vs custom-protocol.
    println!("cargo:rerun-if-changed=tauri.conf.json");
    tauri_build::build()
}
