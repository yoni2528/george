fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=src/capture_mac.m");
        cc::Build::new().file("src/capture_mac.m").flag("-fobjc-arc").flag("-fblocks").compile("capture_mac");
        // @available needs compiler-rt when targeting older macOS releases.
        // Rust passes -nodefaultlibs, so clang won't add the runtime for us.
        let runtime = std::process::Command::new("xcrun")
            .args(["clang", "-print-file-name=libclang_rt.osx.a"])
            .output()
            .expect("locate the macOS Clang runtime");
        let path = String::from_utf8(runtime.stdout).expect("Clang runtime path");
        assert!(runtime.status.success() && std::path::Path::new(path.trim()).is_file(), "missing macOS Clang runtime");
        println!("cargo:rustc-link-arg={}", path.trim());
        for framework in ["ScreenCaptureKit", "CoreGraphics", "ImageIO", "Foundation"] {
            println!("cargo:rustc-link-lib=framework={framework}");
        }
    }
    tauri_build::build()
}
