fn main() {
    println!("cargo:rerun-if-changed=native/platform.m");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    cc::Build::new()
        .file("native/platform.m")
        .flag("-fobjc-arc")
        .flag("-fblocks")
        .flag("-mmacosx-version-min=13.3")
        .warnings(true)
        .compile("micdrop_native");
    for framework in [
        "AppKit",
        "Foundation",
        "ApplicationServices",
        "AVFoundation",
        "Security",
        "Carbon",
        "ScreenCaptureKit",
        "CoreMedia",
        "AudioToolbox",
    ] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
}
