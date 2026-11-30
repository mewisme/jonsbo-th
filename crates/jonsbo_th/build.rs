fn main() {
    println!("cargo:rerun-if-changed=../../assets/logo/icon.ico");
    winresource::WindowsResource::new()
        .set_icon("../../assets/logo/icon.ico")
        .set("FileDescription", "Jonsbo TH Service")
        .set("ProductName", "Jonsbo TH")
        .compile()
        .expect("embed exe icon");
}
