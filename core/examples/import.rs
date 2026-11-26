//! Dev helper: import a Stream Dock folder into a LiteDock data folder.
//! cargo run -p litedock-core --example import -- <StreamDock dir> <LiteDock data dir>
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let out = std::path::Path::new(&a[2]);
    let (scenes, rep) =
        litedock_core::importer::import_streamdock_dir(std::path::Path::new(&a[1]), &out.join("images"), true).unwrap();
    let cfg = litedock_core::model::Config { scenes, ..Default::default() };
    cfg.save(&out.join("config.json")).unwrap();
    println!("{}", serde_json::to_string_pretty(&rep).unwrap());
}
