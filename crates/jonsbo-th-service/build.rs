fn main() {
    println!("cargo:rerun-if-changed=../../assets/logo/icon.ico");
    winresource::WindowsResource::new()
        .set_icon("../../assets/logo/icon.ico")
        .set("FileDescription", "Jonsbo TH Service")
        .set("ProductName", "Jonsbo TH")
        .set("CompanyName", "Mew")
        .set("LegalCopyright", "Copyright (c) 2025-2026 Mew")
        .compile()
        .expect("embed exe icon");
}
