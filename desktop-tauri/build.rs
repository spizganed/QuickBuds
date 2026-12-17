//! Strings and icons from the phone app's resources (`res_build.rs`), then Tauri's own build step.

include!("res_build.rs");

fn main() {
    generate();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=src/bt_macos.m");
        println!("cargo:rerun-if-changed=src/panel_macos.m");
        cc::Build::new()
            .file("src/bt_macos.m")
            .file("src/panel_macos.m")
            .flag("-fno-objc-arc")
            .flag("-fobjc-exceptions")
            .compile("quickbuds_bt_macos");
        println!("cargo:rustc-link-lib=framework=IOBluetooth");
        println!("cargo:rustc-link-lib=framework=Foundation");
        println!("cargo:rustc-link-lib=framework=AppKit");
    }
    tauri_build::build();
}
