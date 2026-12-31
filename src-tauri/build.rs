fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=native/mac.m");
        println!("cargo:rerun-if-changed=native/placement.h");
        println!("cargo:rerun-if-changed=native/terminal.h");
        println!("cargo:rerun-if-changed=native/center.m");
        println!("cargo:rustc-link-arg=-Wl,-weak_framework,ScreenCaptureKit");
        println!("cargo:rerun-if-changed=native/reports.m");
        cc::Build::new()
            .file("native/mac.m")
            .file("native/center.m")
            .file("native/reports.m")
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .flag("-mmacosx-version-min=11.0")
            .compile("workbench_native");
        for name in [
            "Security",
            "AppKit",
            "ApplicationServices",
            "ImageIO",
            "UniformTypeIdentifiers",
        ] {
            println!("cargo:rustc-link-lib=framework={name}");
        }
    }
    tauri_build::build()
}
