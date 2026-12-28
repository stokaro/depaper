//! Make two PDFs with a fresh signature or password protection.

use std::{fs, path::Path, process::Command};

use depaper_test_documents::{create, signed::signed_pdf};
use serde::Serialize;

#[derive(Serialize)]
struct Facts {
    name: &'static str,
    pages: u8,
    contains: &'static str,
    password: Option<&'static str>,
    date: Option<&'static str>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [directory] = &args[..] else {
        return Err("usage: protected_pdfs <new directory>".into());
    };
    let folder = Path::new(directory);
    fs::create_dir(folder)?;

    let sentence = "The key to the cedar shed is back on its hook.";
    let content = format!("BT /F 12 Tf 60 700 Td ({sentence}) Tj ET");
    let signed = Facts {
        name: "signed.pdf",
        pages: 1,
        contains: sentence,
        password: None,
        date: None,
    };
    fs::write(folder.join(signed.name), signed_pdf(&content, None))?;

    let password = "garden-sample";
    let locked = Facts {
        name: "locked.pdf",
        pages: 1,
        contains: "Marlowe Street Boiler Service",
        password: Some(password),
        date: Some("2025-03-14"),
    };
    let scratch = tempfile::tempdir()?;
    let input = scratch.path().join("letter.pdf");
    let letter = create("text-base-fonts.pdf").expect("the sample letter");
    fs::write(&input, letter.content)?;
    let result = Command::new("qpdf")
        .args(["--encrypt", password, password, "256", "--"])
        .arg(&input)
        .arg(folder.canonicalize()?.join(locked.name))
        .status()?;
    if !result.success() {
        return Err("qpdf could not protect the sample letter".into());
    }
    fs::write(
        folder.join("facts.json"),
        serde_json::to_vec_pretty(&[signed, locked])?,
    )?;
    Ok(())
}
