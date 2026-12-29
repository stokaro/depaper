//! Rebuild a small set of formatting elements from the release page. Only
//! plain text and checked HTTPS links can supply values to the output.

use html5gum::{Token, Tokenizer};
use url::Url;

fn escape(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
}

fn formatting(name: &[u8]) -> Option<&str> {
    let name = std::str::from_utf8(name).ok()?;
    match name {
        "p" | "ul" | "ol" | "li" | "strong" | "em" | "pre" | "code" | "blockquote" | "h2"
        | "h3" | "h4" | "del" | "a" => Some(name),
        _ => None,
    }
}

fn link(value: &[u8]) -> Option<Url> {
    let url = Url::parse(std::str::from_utf8(value).ok()?).ok()?;
    (url.scheme() == "https" && url.username().is_empty() && url.password().is_none())
        .then_some(url)
}

pub(super) fn safe(html: &str) -> String {
    let mut out = String::new();
    let mut skip = None;
    for token in Tokenizer::new(html).flatten() {
        if let Some(name) = &skip {
            if matches!(token, Token::EndTag(tag) if &tag.name == name) {
                skip = None;
            }
            continue;
        }
        match token {
            Token::String(text) => escape(&mut out, &String::from_utf8_lossy(&text)),
            Token::StartTag(tag) => match tag.name.as_slice() {
                b"script" | b"style" | b"iframe" | b"template" | b"svg" | b"math" => {
                    skip = Some(tag.name);
                }
                b"br" => out.push_str("<br>"),
                name => {
                    let Some(name) = formatting(name) else {
                        continue;
                    };
                    out.push('<');
                    out.push_str(name);
                    if name == "a"
                        && let Some(href) = tag.attributes.get(b"href".as_slice())
                        && let Some(url) = link(href)
                    {
                        out.push_str(" href=\"");
                        escape(&mut out, url.as_str());
                        out.push_str("\" target=\"_blank\" rel=\"noopener noreferrer\"");
                    }
                    out.push('>');
                }
            },
            Token::EndTag(tag) => {
                if let Some(name) = formatting(&tag.name) {
                    out.push_str("</");
                    out.push_str(name);
                    out.push('>');
                }
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_formatting_and_safe_links_survive() {
        let html = concat!(
            "<p onclick='x'>One &lt; two<br><strong>text</strong></p>",
            "<form><input><img src='https://example.org/a'></form>",
            "<script>ignored</script><style>body {}</style><svg><a>hidden</a></svg>",
            "<a href='javascript:bad'>label</a><a href='//elsewhere'>relative</a>",
            "<a href='https://example.org/?a=1&amp;b=2' style='color:red'>more</a>"
        );
        assert_eq!(
            safe(html),
            concat!(
                "<p>One &lt; two<br><strong>text</strong></p>",
                "<a>label</a><a>relative</a>",
                "<a href=\"https://example.org/?a=1&amp;b=2\" target=\"_blank\" ",
                "rel=\"noopener noreferrer\">more</a>"
            )
        );
    }
}
