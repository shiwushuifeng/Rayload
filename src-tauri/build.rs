fn main() {
    println!("cargo:rerun-if-changed=tauri.conf.json");
    let config: serde_json::Value =
        serde_json::from_str(include_str!("tauri.conf.json")).expect("valid Tauri configuration");
    println!(
        "cargo:rustc-env=DESKTOP_APP_ID={}",
        config["identifier"]
            .as_str()
            .expect("application identifier")
    );
    tauri_build::build();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
        // Make Tauri's existing manifest available to the library test harness.
        println!(
            "cargo:rustc-link-search=native={}",
            std::env::var("OUT_DIR").expect("Cargo OUT_DIR")
        );
    }
}
