fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=Cargo.toml");
        println!("cargo:rerun-if-changed=assets/BandWurm.ico");

        let mut res = winresource::WindowsResource::new();
        let pkg_desc = option_env!("CARGO_PKG_DESCRIPTION").unwrap_or("");
        let file_desc = if pkg_desc.trim().is_empty() {
            "BandWurm"
        } else {
            pkg_desc
        };

        res.set("ProductName", "BandWurm");
        res.set("InternalName", "bandwurm");
        res.set("OriginalFilename", "BandWurm.exe");
        res.set("FileDescription", file_desc);
        res.set("CompanyName", "Daniel Rösch");
        res.set("LegalCopyright", "© 2027 Daniel Rösch");
        res.set("Comments", "daniel.roesch91@gmail.com");
        res.set_icon("assets/BandWurm.ico");

        if let Err(err) = res.compile() {
            println!("cargo:warning=Windows-Ressourcen konnten nicht eingebettet werden: {err}");
        }
    }
}
