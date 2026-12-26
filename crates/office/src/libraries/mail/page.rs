//! The pages with the header of a mail and its plain text.

use std::fmt::Write as _;

use craft_html::escape;
use jiff::tz::TimeZone;

use super::clean::{link, write_tag};
use super::letter::Letter;

/// The words of these pages, for the text of the document. Programs that read
/// this text know the labels, so they are always English.
pub fn text(letter: &Letter) -> String {
    let mut lines = vec![
        format!("Subject: {}", letter.subject),
        format!("From: {}", letter.from.first().map_or("", String::as_str)),
        format!("To: {}", letter.to.join(", ")),
    ];
    for (label, addresses) in [("CC", &letter.cc), ("BCC", &letter.bcc)] {
        if !addresses.is_empty() {
            lines.push(format!("{label}: {}", addresses.join(", ")));
        }
    }
    if !letter.attachments.is_empty() {
        lines.push(format!("Attachments: {}", attachments(letter)));
    }
    lines.join("\n\n")
}

fn attachments(letter: &Letter) -> String {
    let files = letter.attachments.iter();
    let files = files.map(|file| format!("{} ({})", file.name, file.size()).trim().to_owned());
    files.collect::<Vec<_>>().join(", ")
}

/// The HTML for the same with the plain text below, and the words of the mail
/// in it.
pub fn draw(letter: &Letter, zone: &TimeZone) -> (String, String) {
    let date = letter
        .date
        .map(|date| date.at(zone).strftime("%Y-%m-%d %H:%M").to_string());
    let rows = [
        ("Date", date.unwrap_or_default()),
        ("From", letter.from.join(", ")),
        ("To", letter.to.join(", ")),
        ("CC", letter.cc.join(", ")),
        ("BCC", letter.bcc.join(", ")),
        ("Attachments", attachments(letter)),
    ];
    let mut shown = letter.subject.clone();
    let mut html = String::from("<div style=\"font-family:Arial;font-size:10pt\">");
    if !letter.subject.is_empty() {
        let subject = escape(&letter.subject);
        let _ = write!(
            html,
            "<p style=\"font-size:15pt;margin:4pt 0 8pt 0\"><b>{subject}</b></p>"
        );
    }
    html.push_str("<table>");
    for (label, value) in rows.iter().filter(|(_, value)| !value.is_empty()) {
        let _ = write!(
            html,
            "<tr><td width=\"110\" valign=\"top\" style=\"color:#555555\">{label}</td>\
             <td width=\"660\" valign=\"top\">{}</td></tr>",
            with_links(value)
        );
        shown = format!("{shown} {value}");
    }
    html.push_str("</table><hr>");
    for text in &letter.plain {
        shown = format!("{shown} {text}");
        for line in text.trim_end().lines() {
            let line = if line.trim().is_empty() {
                "&nbsp;".into()
            } else {
                with_links(line)
            };
            let _ = write!(
                html,
                "<p style=\"white-space:pre-wrap;margin:0\">{line}</p>"
            );
        }
    }
    html.push_str("</div>");
    (html, shown)
}

/// The text for HTML. Web addresses and mail addresses in it become links.
fn with_links(text: &str) -> String {
    let mut html = String::new();
    let is_border = |sign: char| sign.is_whitespace() || "<>\"".contains(sign);
    for word in text.split_inclusive(is_border) {
        let whole = word.trim_end_matches(is_border);
        let address = whole.trim_start_matches(['(', '[', '{', '\'', ',', ';']);
        let before = whole.len() - address.len();
        let address = without_end(address);
        let Some(target) = target(address) else {
            html.push_str(&escape(word));
            continue;
        };
        html.push_str(&escape(word.get(..before).unwrap_or_default()));
        write_tag(&mut html, "a", &[("href".into(), target)]);
        html.push_str(&escape(address));
        html.push_str("</a>");
        html.push_str(&escape(
            word.get(before + address.len()..).unwrap_or_default(),
        ));
    }
    html
}

/// Signs that belong to the sentence around an address.
fn without_end(address: &str) -> &str {
    let mut address = address;
    loop {
        let shorter = address.trim_end_matches(['.', ',', ';', ':', '!', '?', '\'', '*']);
        // Some addresses have brackets inside.
        let is_open = |open: char, close: char| {
            shorter.ends_with(close)
                && shorter.matches(open).count() < shorter.matches(close).count()
        };
        let has_bracket = is_open('(', ')') || is_open('[', ']') || is_open('{', '}');
        let shorter = if has_bracket {
            &shorter[..shorter.len() - 1]
        } else {
            shorter
        };
        if shorter.len() == address.len() {
            return address;
        }
        address = shorter;
    }
}

fn target(address: &str) -> Option<String> {
    let lower = address.to_ascii_lowercase();
    let has = |start: &str| lower.len() > start.len() && lower.starts_with(start);
    if has("http://") || has("https://") || has("mailto:") {
        return link(address.into());
    }
    if has("www.") {
        return link(format!("https://{address}"));
    }
    let (name, domain) = address.split_once('@')?;
    let is_name = |sign: char| sign.is_alphanumeric() || "!#$&'*+-/=^_`{|}~.".contains(sign);
    let is_domain = |sign: char| sign.is_alphanumeric() || sign == '-' || sign == '.';
    let parts = domain.split('.');
    let is_address = !name.is_empty()
        && name.chars().all(is_name)
        && domain.chars().all(is_domain)
        && domain.contains('.')
        && parts.into_iter().all(|part| !part.is_empty());
    is_address
        .then(|| link(format!("mailto:{address}")))
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_in_a_text_becomes_a_link() {
        let link = |target: &str, text: &str| format!("<a href=\"{target}\">{text}</a>");
        for (text, wanted) in [
            (
                "See https://a.test/x?a=1&b=2.",
                format!(
                    "See {}.",
                    link(
                        "https://a.test/x?a=1&amp;b=2",
                        "https://a.test/x?a=1&amp;b=2"
                    )
                ),
            ),
            (
                "(www.a.test/x_(y))",
                format!("({})", link("https://www.a.test/x_(y)", "www.a.test/x_(y)")),
            ),
            (
                "<ada@a.test>, or",
                format!("&lt;{}&gt;, or", link("mailto:ada@a.test", "ada@a.test")),
            ),
            (
                "5 < 6 & @ada, ada@home, www.",
                "5 &lt; 6 &amp; @ada, ada@home, www.".into(),
            ),
        ] {
            assert_eq!(with_links(text), wanted);
        }
    }
}
