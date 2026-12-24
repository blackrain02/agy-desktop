fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // Cross-compiling from Linux: winresource needs llvm-rc from PATH or RC_PATH.
        if std::env::var_os("RC_PATH").is_none() {
            for cand in [
                "/usr/lib/llvm-19/bin/llvm-rc",
                "/usr/lib/llvm-18/bin/llvm-rc",
                "/usr/bin/llvm-rc",
            ] {
                if std::path::Path::new(cand).is_file() {
                    std::env::set_var("RC_PATH", cand);
                    break;
                }
            }
        }
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/app.ico");
        res.set("ProductName", "agy desktop");
        res.set("FileDescription", "agy desktop — Windows client for Antigravity CLI");
        res.set("ProductVersion", env!("CARGO_PKG_VERSION"));
        res.set("FileVersion", env!("CARGO_PKG_VERSION"));
        match res.compile() {
            Ok(()) => println!("cargo:warning=Windows resources compiled (icon embedded)"),
            Err(e) => println!("cargo:warning=failed to compile Windows resources: {e}"),
        }
    }
}
