fn main() {
    // Embed the icon and version info into the Windows .exe.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("packaging/micmixer.ico");
        res.set("FileDescription", "MicMixer");
        res.set("ProductName", "MicMixer");
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not embed Windows icon: {e}");
        }
    }
}
