//! Optional larger fixtures for page tests.

use std::fs;
use std::path::Path;

use depaper_test_documents::page_samples::{register, slips};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [directory] = &args[..] else {
        return Err("usage: page_samples <new directory>".into());
    };
    let folder = Path::new(directory);
    fs::create_dir(folder)?;
    let documents = [register(), slips()];
    for document in &documents {
        fs::write(folder.join(document.name), &document.content)?;
    }
    fs::write(
        folder.join("facts.json"),
        serde_json::to_string(&documents)?,
    )?;
    Ok(())
}
