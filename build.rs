fn main() {
    // Icône et informations de version de l'exécutable Windows.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=packaging/windows/cps-limiter.ico");
        winresource::WindowsResource::new()
            .set_icon("packaging/windows/cps-limiter.ico")
            .set("ProductName", "CPS Limiter")
            .set("FileDescription", "CPS Limiter")
            .compile()
            .expect("ressources Windows");
    }
}
