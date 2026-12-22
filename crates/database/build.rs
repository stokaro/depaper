//! Puts the migration files into the program, so that a server always has the
//! migrations of its own version.

use std::fmt::Write;
use std::path::Path;
use std::{env, fs};

fn main() {
    let layout = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("layout");
    let mut code = String::new();
    for system in ["sqlite", "postgres", "mariadb"] {
        let directory = layout.join(system);
        println!("cargo::rerun-if-changed={}", directory.display());
        let mut files: Vec<_> = fs::read_dir(&directory)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        files.sort();
        writeln!(code, "const {}: Files = &[", system.to_uppercase()).unwrap();
        for file in files {
            let name = file.file_name().unwrap().to_str().unwrap();
            writeln!(code, "    ({name:?}, include_str!({file:?})),").unwrap();
        }
        writeln!(code, "];").unwrap();
    }
    fs::write(
        Path::new(&env::var("OUT_DIR").unwrap()).join("migrations.rs"),
        code,
    )
    .unwrap();
}
