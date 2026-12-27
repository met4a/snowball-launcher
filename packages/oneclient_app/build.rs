fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("icons/icon.ico");

        let version = env!("CARGO_PKG_VERSION");
        res.set("CompanyName", "Snowball Client");
        res.set("ProductName", "Snowball Client");
        res.set("FileDescription", "Snowball Client");
        res.set(
            "LegalCopyright",
            "© 2026 Polyfrost and Snowball Client contributors, GPL-3.0",
        );
        res.set("OriginalFilename", "snowball_client.exe");
        res.set("InternalName", "snowball_client");
        res.set("FileVersion", version);
        res.set("ProductVersion", version);

        res.compile()
            .expect("failed to embed Windows icon resource");
    }
}
