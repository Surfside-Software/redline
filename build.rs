fn main() {
    println!("cargo::rerun-if-env-changed=REDLINE_UPDATE_PUBLIC_KEY");
    if let Ok(key) = std::env::var("REDLINE_UPDATE_PUBLIC_KEY")
        && !key.is_empty()
    {
        assert!(
            key.len() == 64
                && key
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()),
            "REDLINE_UPDATE_PUBLIC_KEY must be 32 bytes of lowercase hex"
        );
        let version = env!("CARGO_PKG_VERSION");
        println!("cargo::rustc-env=REDLINE_RELEASE=redline-update-v1:{version}:{key}");
    }
    // The default MSVC stack overflows on the Rune debug snapshot path.
    // Reserve the same 8 MiB as a typical Linux main thread for this binary.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
        println!("cargo::rustc-link-arg-bin=redline=/STACK:8388608");
        #[cfg(windows)]
        winresource::WindowsResource::new()
            .set("ProductName", "Redline")
            .set("FileDescription", "Redline plan review")
            .set_icon("assets/redline.ico")
            .compile()
            .expect("embed Windows app resources");
    }
    println!("cargo::rerun-if-changed=assets/redline.ico");
    println!("cargo::rerun-if-changed=build.rs");
}
