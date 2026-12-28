//! Verify a test signature independently with Poppler.

use std::fs;
use std::path::Path;
use std::process::Command;

/// Asks poppler whether the signature fits the file.
pub fn is_valid(folder: &Path, content: &[u8]) -> bool {
    let file = folder.join("signed.pdf");
    fs::write(&file, content).unwrap();
    let mut command = Command::new("pdfsig");
    let output = command.arg("-nocert").arg(file).output().unwrap();
    let answer = String::from_utf8_lossy(&output.stdout);
    answer.contains("Signature is Valid") && answer.contains("Total document signed")
}
