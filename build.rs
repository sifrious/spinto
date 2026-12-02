//! Checks that the built frontend is there, and rebuilds the crate when an embedded folder changes.
//!
//! `laravel::embed!("dist")` embeds the frontend Vite builds into dist/, which git leaves out. The published crate
//! ships it; a build from a clone needs it built first, so an empty dist/ stops here with the command to run rather
//! than compiling a dashboard with no script or stylesheet. The notices for what the two files bundle go with them.
//!
//! `laravel::db::migrations!` and `laravel::embed!("dist")` read their folders at compile time, but Cargo doesn't
//! track the files a macro reads, so without these a new migration or a fresh `npm run build` could be left out.
use std::path::Path;

fn main() {
    println!("cargo::rerun-if-changed=database/migrations");
    println!("cargo::rerun-if-changed=dist");

    let dist = Path::new(env!("CARGO_MANIFEST_DIR")).join("dist");
    let missing: Vec<&str> = ["app.js", "app.css", "THIRD-PARTY-NOTICES.md"]
        .into_iter()
        .filter(|file| !dist.join(file).is_file())
        .collect();

    if !missing.is_empty() {
        println!(
            "cargo::error=Spinto's frontend isn't built: dist/ has no {}. Run `npm ci && npm run build` in {} first.",
            missing.join(" or "),
            env!("CARGO_MANIFEST_DIR"),
        );
    }
}
