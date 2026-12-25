//! Formulas as one line of text. WordCraft leaves out those of a Rich Text file.

/// A part of a formula while its group is open. A group without a name is one too.
#[derive(Debug, Default)]
pub struct Part {
    name: String,
    text: String,
    parts: Vec<(String, String)>,
}

/// The sign of a sum or an integral, an accent, the brackets, the kind of a
/// fraction, and the place of a bar.
const SIGNS: [&str; 6] = ["mchr", "mbegChr", "mendChr", "msepChr", "mtype", "mpos"];

impl Part {
    /// The first name in the group decides what it is.
    pub fn name(&mut self, name: &str) {
        if self.name.is_empty() && name.starts_with('m') {
            self.name = name.to_owned();
        }
    }

    pub fn push(&mut self, text: &str) {
        self.text += text;
    }

    /// Takes a part whose group has ended.
    pub fn add(&mut self, part: Self) {
        let is_sign = SIGNS.contains(&part.name.as_str());
        let is_setting = part.name.ends_with("Pr") || part.name == "mctrlPr";
        if is_setting {
            self.parts.extend(part.parts);
            return;
        }
        let name = part.name.clone();
        let text = part.finish();
        if !is_sign {
            self.text += &text;
        }
        self.parts.push((name, text));
    }

    pub fn finish(self) -> String {
        let all = |name: &str| -> Vec<&str> {
            let parts = self.parts.iter().filter(|part| part.0 == name);
            parts.map(|part| part.1.trim()).collect()
        };
        let one = |name: &str| all(name).first().copied();
        let get = |name: &str| one(name).unwrap_or_default();
        let low = |name: &str| marked('_', get(name));
        let high = |name: &str| marked('^', get(name));
        match self.name.as_str() {
            // Without the bar it is no fraction, for example in "n over k".
            "mf" => {
                let bar = if get("mtype") == "noBar" {
                    '\u{a6}'
                } else {
                    '/'
                };
                format!("{}{bar}{}", whole(get("mnum")), whole(get("mden")))
            }
            "msSup" => whole(get("me")) + &high("msup"),
            "msSub" => whole(get("me")) + &low("msub"),
            "msSubSup" => whole(get("me")) + &low("msub") + &high("msup"),
            "msPre" => low("msub") + &high("msup") + &whole(get("me")),
            "mlimLow" => whole(get("me")) + &low("mlim"),
            "mlimUpp" => whole(get("me")) + &high("mlim"),
            "mrad" => format!("{}\u{221a}{}", get("mdeg"), whole(get("me"))),
            "mnary" => {
                let sign = one("mchr").filter(|sign| !sign.is_empty());
                let sign = sign.unwrap_or("\u{222b}");
                format!("{sign}{}{} {}", low("msub"), high("msup"), get("me"))
            }
            // The signs without a name in the file are those of the standard. Those of
            // Unicode for an accent stand after the letter.
            "macc" => whole(get("me")) + one("mchr").unwrap_or("\u{302}"),
            "mbar" if get("mpos") == "top" => whole(get("me")) + "\u{305}",
            "mbar" => whole(get("me")) + "\u{332}",
            "mgroupChr" => whole(get("me")) + one("mchr").unwrap_or("\u{23df}"),
            "md" => {
                let start = one("mbegChr").unwrap_or("(");
                let between = one("msepChr").unwrap_or("|");
                let end = one("mendChr").unwrap_or(")");
                format!("{start}{}{end}", all("me").join(between))
            }
            "mm" => format!("[{}]", all("mmr").join("; ")),
            "mmr" => all("me").join(" "),
            "meqArr" => all("me").join("; "),
            _ => self.text,
        }
    }
}

/// A part that keeps its meaning beside others.
fn whole(text: &str) -> String {
    if text.chars().nth(1).is_none() {
        text.to_owned()
    } else {
        format!("({text})")
    }
}

fn marked(mark: char, text: &str) -> String {
    if text.is_empty() {
        String::new()
    } else {
        format!("{mark}{}", whole(text))
    }
}
