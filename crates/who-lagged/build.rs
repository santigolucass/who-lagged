fn main() {
    // Only when building for Windows: run elevated (ETW frame capture needs admin) and be DPI-aware.
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        use embed_manifest::manifest::{DpiAwareness, ExecutionLevel};
        // The MSVC path needs mt.exe, which cross-builds from macOS don't have. The GNU path writes a
        // plain COFF resource object that lld-link and link.exe both accept, so use it for every target.
        if let Ok(t) = std::env::var("TARGET") {
            std::env::set_var("TARGET", t.replace("-msvc", "-gnu"));
        }
        embed_manifest::embed_manifest(
            embed_manifest::new_manifest("WhoLagged")
                .requested_execution_level(ExecutionLevel::RequireAdministrator)
                .dpi_awareness(DpiAwareness::PerMonitorV2),
        )
        .expect("embed manifest");
    }
    println!("cargo:rerun-if-changed=build.rs");
}
