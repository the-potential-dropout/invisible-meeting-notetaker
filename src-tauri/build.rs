fn main() {
    // whisper.cpp's Metal backend uses Objective-C `@available(...)` checks, which call
    // `__isPlatformVersionAtLeast` from clang's runtime library. Rust links with
    // `-nodefaultlibs` on macOS, so add clang's runtime explicitly.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        if let Ok(out) = std::process::Command::new("clang").arg("--print-runtime-dir").output() {
            let dir = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !dir.is_empty() && std::path::Path::new(&dir).join("libclang_rt.osx.a").exists() {
                println!("cargo:rustc-link-search=native={dir}");
                println!("cargo:rustc-link-lib=static=clang_rt.osx");
            } else {
                println!("cargo:warning=clang runtime not found at '{dir}'; Metal build may fail to link");
            }
        }
    }
    tauri_build::build()
}
