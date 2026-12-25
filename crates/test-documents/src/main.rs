//! Writes the synthetic documents into a folder.

use std::error::Error;
use std::path::PathBuf;

use depaper_test_documents::{office, old_sheet, open, rich_text};

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let [folder] = arguments.as_slice() else {
        return Err("name the folder for the documents".into());
    };
    let folder = PathBuf::from(folder);
    std::fs::create_dir_all(&folder)?;
    let mut documents = Vec::new();
    for name in depaper_test_documents::names() {
        let document = depaper_test_documents::create(name).expect("the name is from the list");
        std::fs::write(folder.join(name), &document.content)?;
        documents.push(document);
    }
    let facts = serde_json::to_string(&documents)?;
    std::fs::write(folder.join("facts.json"), facts + "\n")?;
    for (name, document) in [
        ("letter.docx", office::docx()),
        ("table.xlsx", office::xlsx()),
        ("talk.pptx", office::pptx()),
        ("table.ods", open::ods()),
    ] {
        std::fs::write(folder.join(name), office::pack(&document.parts))?;
    }
    std::fs::write(folder.join("table.xls"), old_sheet::table().content)?;
    std::fs::write(folder.join("letter.rtf"), rich_text::letter().content)?;
    println!("{} documents in {}", documents.len(), folder.display());
    Ok(())
}
