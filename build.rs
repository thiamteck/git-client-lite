fn main() {
    let config = slint_build::CompilerConfiguration::new().with_style("fluent-dark".into());
    slint_build::compile_with_config("ui/main.slint", config).unwrap();

    println!("cargo:rerun-if-changed=packaging/app.ico");
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon("packaging/app.ico").set("ProductName", "Git Client Lite");
    resource.set("FileDescription", "Git Client Lite").set("LegalCopyright", "Copyright (c) 2026 thiamteck");
    resource.compile().unwrap();
}
