//! Converts files for measurements: `convert <folder> <file>...` writes the
//! text, the PDF and a report for each file into the folder.

use std::path::Path;

use depaper_office::{Kind, MailLayout, convert, convert_mail, mail_properties, properties};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let folder = arguments.next().ok_or("no folder")?;
    for file in arguments {
        let path = Path::new(&file);
        let end = path.extension().and_then(|end| end.to_str());
        let name = path.file_name().ok_or("no name")?.to_string_lossy();
        let out = |end: &str| Path::new(&folder).join(format!("{name}.{end}"));
        let kind = match end.ok_or("no extension")? {
            "eml" => {
                let zone = jiff::tz::TimeZone::fixed(jiff::tz::offset(1));
                match convert_mail(path, MailLayout::default(), &zone) {
                    Ok(mail) => {
                        std::fs::write(out("txt"), &mail.text)?;
                        for (number, pdf) in mail.pages.iter().enumerate() {
                            std::fs::write(out(&format!("{number}.pdf")), pdf)?;
                        }
                        let lines = mail_properties(path, &zone);
                        let report =
                            format!("{:?}\n{:#?}\n{lines:#?}\n", mail.created, mail.missing);
                        std::fs::write(out("report"), report)?;
                    }
                    Err(error) => std::fs::write(out("report"), error.to_string())?,
                }
                continue;
            }
            "docx" => Kind::Docx,
            "doc" => Kind::Doc,
            "odt" => Kind::Odt,
            "rtf" => Kind::Rtf,
            "xlsx" => Kind::Xlsx,
            "xls" => Kind::Xls,
            "ods" | "ots" => Kind::Ods,
            "pptx" | "ppsx" => Kind::Pptx,
            "ppt" => Kind::Ppt,
            "odp" | "otp" => Kind::Odp,
            "odg" | "otg" => Kind::Odg,
            other => return Err(format!("unknown type {other}").into()),
        };
        let converted = convert(path, kind)?;
        std::fs::write(out("txt"), &converted.text)?;
        for (at, pdf) in converted.pdfs.iter().enumerate() {
            let end = if at == 0 {
                "pdf".into()
            } else {
                format!("{at}.pdf")
            };
            std::fs::write(out(&end), pdf)?;
        }
        let report = format!("{:#?}\n{:#?}\n", properties(path), converted.missing);
        std::fs::write(out("report"), report)?;
    }
    Ok(())
}
