// rust-embed needs web/dist to exist at compile time. A fresh clone has not built the UI yet,
// so make an empty folder; the server then shows a "UI not built" page instead of failing to compile.
fn main() {
    let dist = std::path::Path::new("web/dist");
    if !dist.exists() {
        let _ = std::fs::create_dir_all(dist);
    }
    println!("cargo:rerun-if-changed=build.rs");
}
