//! A text PDF and ten scanned pages for the import comparison.
use std::fs;
use std::path::Path;

use depaper_test_documents::page_samples::import_pdfs;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [directory] = &args[..] else {
        return Err("usage: import_pdfs <new directory>".into());
    };
    let folder = Path::new(directory);
    fs::create_dir(folder)?;
    for document in import_pdfs() {
        fs::write(folder.join(document.name), document.content)?;
    }
    Ok(())
}
