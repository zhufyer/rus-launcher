fn main() {
    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/icon.ico");
        resource.set("ProductName", "Rus Launcher");
        resource.set("FileDescription", "Rus Launcher");
        resource.set("CompanyName", "Zhufyer Play");
        resource.set("LegalCopyright", "Copyright (c) 2026 Zhufyer Play. MIT licence.");
        if let Err(error) = resource.compile() {
            println!("cargo:warning=could not add the icon: {error}");
        }
    }
}
