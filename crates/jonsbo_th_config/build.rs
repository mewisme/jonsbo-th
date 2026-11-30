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
        .set_manifest(MANIFEST)
        .compile()
        .expect("embed exe icon");
}

/// The GUI always runs elevated (UAC prompt at launch) so service control needs no further prompts.
const MANIFEST: &str = r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="requireAdministrator" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
</assembly>"#;
