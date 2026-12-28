//! Write invented messages to a new directory. No mail leaves this process.

use std::{env, fs, path::PathBuf};

use depaper_test_documents::mail;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [directory] = args.as_slice() else {
        return Err("give the name of a new directory for the messages".into());
    };
    let folder = PathBuf::from(directory);
    fs::create_dir(&folder)?;
    for (name, data) in mail::samples() {
        fs::write(folder.join(name), data)?;
    }
    Ok(())
}
