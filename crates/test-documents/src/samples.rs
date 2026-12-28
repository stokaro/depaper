//! Write the expected words separately from the page coordinates of the PDF samples.

use std::{fs, path::Path};

use depaper_test_documents::{office, old_sheet, open, rich_text};
use serde::Serialize;

#[derive(Serialize)]
struct Facts {
    name: &'static str,
    pages: u8,
    date: &'static str,
    shown: Vec<&'static str>,
    hidden: Vec<&'static str>,
}

pub fn office(folder: &Path) -> std::io::Result<usize> {
    let mut list = Vec::new();
    let mut write = |name, pages, bytes: &[u8], shown, hidden| {
        fs::write(folder.join(name), bytes)?;
        list.push(Facts {
            name,
            pages,
            date: "2013-12-23",
            shown,
            hidden,
        });
        Ok::<_, std::io::Error>(())
    };
    for (name, pages, document) in [
        ("letter.docx", 2, office::docx()),
        ("table.xlsx", 2, office::xlsx()),
        ("talk.pptx", 2, office::pptx()),
        ("table.ods", 2, open::ods()),
        ("talk.odp", 2, open::odp()),
        ("plan.odg", 3, open::odg()),
    ] {
        write(
            name,
            pages,
            &office::pack(&document.parts),
            document.shown,
            document.hidden,
        )?;
    }
    let old = old_sheet::table();
    write("table.xls", 2, &old.content, old.shown, old.hidden)?;
    let rich = rich_text::letter();
    write(
        "letter.rtf",
        2,
        rich.content.as_bytes(),
        rich.shown,
        rich.hidden,
    )?;
    fs::write(
        folder.join("office.json"),
        serde_json::to_vec_pretty(&list)?,
    )?;
    Ok(list.len())
}
