fn main() {
    #[cfg(target_os = "windows")]
    {
        println!("cargo:rerun-if-changed=../../assets/packaging/podpane.ico");
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/packaging/podpane.ico");
        res.set("ProductName", "Podpane");
        res.set(
            "FileDescription",
            "Native Desktop Client for Docker, Podman, WSL2, and Remote SSH",
        );
        res.set("LegalCopyright", "GPL-3.0-only");
        if let Err(err) = res.compile() {
            println!("cargo:warning=failed to embed Windows icon resource: {err}");
        }
    }
}
