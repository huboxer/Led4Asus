fn main() {
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    println!("cargo:rerun-if-changed=assets/led4asus.rc");
    println!("cargo:rerun-if-changed=assets/led4asus.ico");
    let version = env!("CARGO_PKG_VERSION");
    let defines = [
        format!("APP_VERSION=\"{version}\""),
        format!("VERSION_NUMBERS={},0", version.replace('.', ",")),
    ];
    embed_resource::compile_for("assets/led4asus.rc", ["Led4Asus"], &defines)
        .manifest_optional()
        .unwrap();
}
