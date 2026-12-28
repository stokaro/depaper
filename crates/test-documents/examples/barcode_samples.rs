//! Generate scans and their barcode inventory in a fresh directory.

use std::{fs, path::Path};

use depaper_test_documents::barcodes::samples;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [directory] = &args[..] else {
        return Err("usage: barcode_samples <new directory>".into());
    };
    let folder = Path::new(directory);
    fs::create_dir(folder)?;
    let stacks = samples();
    for stack in &stacks {
        fs::write(folder.join(stack.name), &stack.content)?;
    }
    fs::write(
        folder.join("facts.json"),
        serde_json::to_vec_pretty(&stacks)?,
    )?;
    Ok(())
}
