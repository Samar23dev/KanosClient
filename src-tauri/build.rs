fn main() {
    // Unset legacy env var so tauri-build uses build.windows.staticVCRuntime from tauri.conf.json
    std::env::remove_var("STATIC_VCRUNTIME");
    tauri_build::build();
}

