//! Gives the Windows executable its icon and version details.

fn main() {
    println!("cargo:rerun-if-changed=packaging/bemail.ico");
    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon("packaging/bemail.ico")
            .set("ProductName", "beMAIL")
            .set("FileDescription", "beMAIL");
        if let Err(error) = resource.compile() {
            println!("cargo:warning=no icon in the executable: {error}");
        }
    }
}
