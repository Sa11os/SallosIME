fn main() {
    let package = env!("CARGO_PKG_NAME");
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = if package == "sallos-ime" {
        root
    } else {
        root.join("../..")
    };
    let icon = root.join("packaging/SallosIME.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    let rc = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("sallos.rc");
    std::fs::write(
        &rc,
        format!(
            "1 ICON \"{}\"\n",
            icon.display().to_string().replace('\\', "/")
        ),
    )
    .unwrap();
    embed_resource::compile_for(rc, [package], embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
