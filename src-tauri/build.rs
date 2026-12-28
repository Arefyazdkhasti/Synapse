fn main() {
    #[cfg(target_os = "macos")]
    {
        println!("cargo:rerun-if-changed=objc/macos_notifications.m");
        cc::Build::new()
            .file("objc/macos_notifications.m")
            .flag("-fobjc-arc")
            .compile("synapse_macos_notifications");
        println!("cargo:rustc-link-lib=framework=UserNotifications");
        println!("cargo:rustc-link-lib=framework=Foundation");
    }

    tauri_build::build();
}
