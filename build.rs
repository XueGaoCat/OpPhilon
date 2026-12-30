fn main() {
    println!("cargo:rerun-if-changed=windows.manifest");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
        let root = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        println!("cargo:rustc-link-arg-bin=opphilon=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bin=opphilon=/MANIFESTINPUT:{root}/windows.manifest");
    }
}
