fn main() {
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
