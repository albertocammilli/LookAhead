fn main() {
    slint_build::compile("ui/app.slint").expect("interfaccia Slint");
    #[cfg(windows)]
    {
        let ico = std::path::Path::new("../../installer/logo.ico");
        println!("cargo:rerun-if-changed={}", ico.display());
        if ico.is_file() {
            let mut res = winresource::WindowsResource::new();
            res.set_icon(ico.to_str().expect("percorso icona"));
            res.set("ProductName", "Look Ahead");
            res.set("FileDescription", "Look Ahead — timer per speedcubing");
            res.compile().expect("risorse Windows (icona)");
        }
    }
}
