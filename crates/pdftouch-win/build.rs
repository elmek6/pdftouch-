//! Embeds the Win32 application icon and DPI/common-controls manifest.

fn main() {
    println!("cargo:rerun-if-changed=../../assets/app/pdftouch.ico");
    println!("cargo:rerun-if-changed=pdftouch.manifest");

    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("../../assets/app/pdftouch.ico");
        resource.set_manifest_file("pdftouch.manifest");
        if let Err(error) = resource.compile() {
            eprintln!("could not embed Win32 icon and manifest: {error}");
            std::process::exit(1);
        }
    }
}
