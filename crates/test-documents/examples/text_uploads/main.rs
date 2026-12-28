//! Write invented uploads under safe local names in a new directory.

mod generate;

use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [directory] = &args[..] else {
        return Err("usage: text_uploads <new directory>".into());
    };
    let count = generate::write(Path::new(directory))?;
    println!("{count} text and CSV uploads");
    Ok(())
}
