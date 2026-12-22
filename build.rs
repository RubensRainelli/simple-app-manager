/*
 * Personal and Educational Free License (PEF License / PEFL)
 * Version 1.0 - 2026-05-26
 * Copyright (c) 2026 Rubens Rainelli
 *
 * Contact Details:
 *   Email: rubens@rainelli.it
 *   GitHub: https://github.com/RubensRainelli/
 *   Tel: (+39) 342 811 5882
 *
 * Personal and educational free use permitted.
 * Corporate, business or enterprise use prohibited without written authorization and fee.
 * The full license can be found in the LICENSE file.
 */

fn main() {
    println!("cargo:rerun-if-changed=assets/simple-app-manager.ico");
    println!("cargo:rerun-if-changed=Cargo.toml");

    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/simple-app-manager.ico")
            .set("ProductName", "Simple App Manager")
            .set(
                "FileDescription",
                "Simple App Manager - Desktop launcher and manager for JS, Python/pip, CLI & AppImage apps",
            )
            .set("CompanyName", "Rubens Rainelli")
            .set(
                "LegalCopyright",
                "Copyright (c) 2026 Rubens Rainelli (PEFL v1.0)",
            )
            .set("OriginalFilename", "simple-app-manager.exe")
            .set("InternalName", "simple-app-manager");
        res.compile()
            .expect("failed to compile Windows icon and version resources");
    }
}
