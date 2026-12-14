fn main() {
    println!("cargo:rerun-if-changed=assets/px.ico");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    if cfg!(windows) {
        winresource::WindowsResource::new()
            .set_manifest_file("assets/app.manifest")
            .set_icon("assets/px.ico")
            .set("ProductName", "PX Shell")
            .set("FileDescription", "PX Shell · SSH · SFTP · RDP")
            .compile()
            .expect("Windows resource compiler");
    }
}
