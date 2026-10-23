//! Puts the program's icon (and its name) into `pdftouch.exe`, so Explorer, the taskbar and
//! shortcuts show it. Windows only; elsewhere there is nothing to do.

fn main() {
    println!("cargo:rerun-if-changed=ui");
    if let Err(error) = slint_build::compile("ui/main.slint") {
        eprintln!("the Slint interface did not compile: {error}");
        std::process::exit(1);
    }
    println!("cargo:rerun-if-changed=../../assets/app/pdftouch.ico");
    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("../../assets/app/pdftouch.ico");
        resource.set("ProductName", "PDF Touch+");
        resource.set("FileDescription", "PDF Touch+");
        if let Err(error) = resource.compile() {
            // a missing resource compiler must not stop the build: the program just has no icon
            println!("cargo:warning=the icon was not embedded: {error}");
        }
    }
}
