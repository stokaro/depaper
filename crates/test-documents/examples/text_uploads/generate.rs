use std::fs;
use std::path::Path;

use serde::Serialize;

#[derive(Serialize)]
struct Facts<'a> {
    file: &'a str,
    upload: &'a str,
    encoding: &'a str,
    bytes: usize,
    language: Option<&'a str>,
    date: Option<&'a str>,
    contains: &'a str,
    accept: bool,
}

pub fn write(folder: &Path) -> std::io::Result<usize> {
    fs::create_dir(folder)?;
    let long = format!("{}📄.txt", "a".repeat(247));
    let mut facts = Vec::new();
    for (language, file, upload, line) in [
        (
            "en",
            "english.txt",
            "April.txt",
            "March 14, 2025. The blue counter reads seven.",
        ),
        (
            "de",
            "german.txt",
            "april.txt",
            "14. März 2025. Der grüne Zähler steht auf acht.",
        ),
        (
            "fr",
            "french.txt",
            "Rapport du jour.txt",
            "Le 14 mars 2025. Le compteur est éteint.",
        ),
        (
            "cs",
            "czech.txt",
            "Měření 📄.txt",
            "14. března 2025. Měřidlo ukazuje devět.",
        ),
        (
            "ru",
            "russian.txt",
            "reports/spring.txt",
            "14 марта 2025 г. Показания счётчика сняты.",
        ),
        (
            "ar",
            "arabic.txt",
            "reports\\meter.txt",
            "14 مارس 2025. تمت قراءة العداد.",
        ),
        (
            "zh",
            "chinese.txt",
            long.as_str(),
            "2025年3月14日。蓝色仪表显示七。",
        ),
        (
            "ja",
            "japanese.txt",
            "検針.txt",
            "2025年3月14日。緑のメーターを確認しました。",
        ),
    ] {
        let content = format!("{line}\n");
        fs::write(folder.join(file), &content)?;
        facts.push(Facts {
            file,
            upload,
            encoding: "UTF-8",
            bytes: content.len(),
            language: Some(language),
            date: Some("2025-03-14"),
            contains: line,
            accept: true,
        });
    }

    let mut large = "Green meter reading.\n".repeat(200_000);
    large.push_str("Last copper seal.\n");
    for (file, encoding, content, contains) in [
        (
            "table.csv",
            "UTF-8",
            "name,unit\r\nCafé,liters\r\nÉcole,meters\r\n".as_bytes(),
            "Café",
        ),
        (
            "legacy.txt",
            "Windows-1252",
            &b"Le caf\xe9 ouvre \x96 mardi.\r\n"[..],
            "café",
        ),
        (
            "legacy.csv",
            "Windows-1252",
            b"store,price\r\nCaf\xe9,5 \x80\r\nStade,3 \x80\r\n",
            "Café",
        ),
        ("nul.txt", "UTF-8", b"Before\0After\n", "After"),
        ("large.txt", "UTF-8", large.as_bytes(), "Last copper seal."),
    ] {
        fs::write(folder.join(file), content)?;
        facts.push(Facts {
            file,
            upload: file,
            encoding,
            bytes: content.len(),
            language: None,
            date: None,
            contains,
            accept: file != "nul.txt",
        });
    }
    fs::write(
        folder.join("facts.json"),
        serde_json::to_string_pretty(&facts)?,
    )?;
    Ok(facts.len())
}
