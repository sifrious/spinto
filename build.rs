//! Rebuilds the crate when an embedded folder changes. `laravel::db::migrations!` and
//! `laravel::embed!("dist")` read their folders at compile time, but Cargo doesn't track the files
//! a macro reads, so without these a new migration or a fresh `npm run build` could be left out.
fn main() {
    println!("cargo::rerun-if-changed=database/migrations");
    println!("cargo::rerun-if-changed=dist");
}
