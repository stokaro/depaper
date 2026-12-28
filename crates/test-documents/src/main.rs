//! Writes the synthetic documents into a folder, or many letters to the standard output:
//! `letters german 60 30 1 700` are 700 letters of 60 senders, 30 of 1,000 characters are
//! wrong, and 1 is the first number for the chance.

mod samples;

use std::error::Error;
use std::path::PathBuf;

use depaper_test_documents::letters::{Archive, Language, letters};

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let words: Vec<_> = arguments.iter().filter_map(|word| word.to_str()).collect();
    if let ["letters", language, senders, errors, seed, count] = words[..] {
        let archive = Archive {
            language: match language {
                "german" => Language::German,
                "english" => Language::English,
                "french" => Language::French,
                _ => return Err("the language is german, english or french".into()),
            },
            senders: senders.parse()?,
            errors: errors.parse()?,
            seed: seed.parse()?,
        };
        for letter in letters(archive, count.parse()?) {
            println!("{}", serde_json::to_string(&letter)?);
        }
        return Ok(());
    }
    if let [command, folder] = arguments.as_slice()
        && command == "office"
    {
        let folder = PathBuf::from(folder);
        std::fs::create_dir(&folder)?;
        let count = samples::office(&folder)?;
        println!("{count} office documents in {}", folder.display());
        return Ok(());
    }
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
    let count = documents.len() + samples::office(&folder)?;
    println!("{count} documents in {}", folder.display());
    Ok(())
}
