//! Converts files for measurements: `convert <folder> <file>...` writes the
//! text, the PDF and a report for each file into the folder.

use std::path::Path;

use depaper_office::{Kind, convert};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let folder = arguments.next().ok_or("no folder")?;
    for file in arguments {
        let path = Path::new(&file);
        let end = path.extension().and_then(|end| end.to_str());
        let kind = match end.ok_or("no extension")? {
            "docx" => Kind::Docx,
            "doc" => Kind::Doc,
            "odt" => Kind::Odt,
            "rtf" => Kind::Rtf,
            "xlsx" => Kind::Xlsx,
            "xls" => Kind::Xls,
            "ods" => Kind::Ods,
            "pptx" | "ppsx" => Kind::Pptx,
            "ppt" => Kind::Ppt,
            other => return Err(format!("unknown type {other}").into()),
        };
        let name = path.file_name().ok_or("no name")?.to_string_lossy();
        let out = |end: &str| Path::new(&folder).join(format!("{name}.{end}"));
        let converted = convert(&std::fs::read(path)?, kind)?;
        std::fs::write(out("txt"), &converted.text)?;
        std::fs::write(out("pdf"), &converted.pdf)?;
        let report = format!("{:#?}\n{:#?}\n", converted.metadata, converted.missing);
        std::fs::write(out("report"), report)?;
    }
    Ok(())
}
