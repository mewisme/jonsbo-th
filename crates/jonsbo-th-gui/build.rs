fn main() {
    let config = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config("ui/app.slint", config).expect("slint compile");
    embed_icon();
}

fn embed_icon() {
    println!("cargo:rerun-if-changed=../../assets/logo/icon.ico");
    winresource::WindowsResource::new()
        .set_icon("../../assets/logo/icon.ico")
        .set("FileDescription", "Jonsbo TH")
        .set("ProductName", "Jonsbo TH")
        .compile()
        .expect("embed exe icon");
}
