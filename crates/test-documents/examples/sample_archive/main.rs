//! Write a new directory for import into disposable installations of both servers.

mod generate;

use std::path::Path;
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [count, destination] = &args[..] else {
        return Err("usage: sample_archive <1000|20000|100000> <new directory>".into());
    };
    let count = count.to_str().ok_or("invalid count")?.parse()?;
    let started = Instant::now();
    generate::write(Path::new(destination), count)?;
    println!("{count} documents in {:.2?}", started.elapsed());
    Ok(())
}
