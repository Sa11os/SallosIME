fn main() {
    // COM is loaded dynamically. No client import library is generated, so
    // MSVC's PRIVATE export diagnostic for these four entry points is moot.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-cdylib-link-arg=/NOIMPLIB");
        println!("cargo:rustc-cdylib-link-arg=/IGNORE:4104");
    }
}
