//! Embeds Dawsha's icon in the Windows executable, so Explorer, the taskbar and shortcuts show it.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/icon.ico");
        if let Err(error) = resource.compile() {
            println!("cargo:warning=Could not embed the app icon: {error}");
        }
    }
}
