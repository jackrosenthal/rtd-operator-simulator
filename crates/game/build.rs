//! Gives the Windows program an icon and version information.

fn main() {
    println!("cargo::rerun-if-changed=icon.ico");
    println!("cargo::rerun-if-env-changed=RTD_SIM_VERSION");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let version = std::env::var("RTD_SIM_VERSION")
        .unwrap_or_else(|_| std::env::var("CARGO_PKG_VERSION").unwrap());
    let number = version.split(' ').next().unwrap();
    let mut parts = number.split(['.', '-']).map(|p| p.parse().unwrap_or(0));
    let packed = (0..4).fold(0, |v, _| v << 16 | parts.next().unwrap_or(0_u64));
    winresource::WindowsResource::new()
        .set_icon("icon.ico")
        .set("ProductName", "RTD Operator Simulator")
        .set("FileDescription", "RTD Operator Simulator")
        .set("ProductVersion", &version)
        .set("FileVersion", number)
        .set_version_info(winresource::VersionInfo::PRODUCTVERSION, packed)
        .set_version_info(winresource::VersionInfo::FILEVERSION, packed)
        .compile()
        .expect("compiling the Windows resources");
}
