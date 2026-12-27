//! The names of folders in the form of IMAP: letters outside ASCII are in a
//! variant of UTF-7 (RFC 3501, 5.1.3).

use base64::Engine;
use base64::alphabet::IMAP_MUTF7;
use base64::engine::DecodePaddingMode;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig};

const LETTERS: GeneralPurpose = GeneralPurpose::new(
    &IMAP_MUTF7,
    GeneralPurposeConfig::new()
        .with_encode_padding(false)
        .with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

pub(crate) fn encoded(name: &str) -> String {
    let mut result = String::new();
    let mut others = String::new();
    for sign in name.chars() {
        if matches!(sign, ' '..='~') {
            end(&mut result, &mut others);
            result.push(sign);
            if sign == '&' {
                result.push('-');
            }
        } else {
            others.push(sign);
        }
    }
    end(&mut result, &mut others);
    result
}

/// Writes the letters that are not in ASCII.
fn end(result: &mut String, others: &mut String) {
    if !others.is_empty() {
        let bytes: Vec<_> = others.encode_utf16().flat_map(u16::to_be_bytes).collect();
        *result += &format!("&{}-", LETTERS.encode(bytes));
        others.clear();
    }
}

/// A name that is not right stays as it is. Newer servers send UTF-8.
pub(crate) fn decoded(name: &str) -> String {
    let mut result = String::new();
    let mut rest = name;
    while let Some((before, after)) = rest.split_once('&') {
        let Some((inner, behind)) = after.split_once('-') else {
            break;
        };
        result.push_str(before);
        match (inner.is_empty(), letters(inner)) {
            (true, _) => result.push('&'),
            (false, Some(letters)) => result.push_str(&letters),
            (false, None) => return name.into(),
        }
        rest = behind;
    }
    result + rest
}

fn letters(inner: &str) -> Option<String> {
    let bytes = LETTERS.decode(inner).ok()?;
    let (units, _) = bytes.as_chunks::<2>();
    let units = units.iter().map(|pair| u16::from_be_bytes(*pair));
    String::from_utf16(&units.collect::<Vec<_>>()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_have_the_form_of_the_standard() {
        for (name, form) in [
            ("INBOX", "INBOX"),
            ("Rechnungen/März", "Rechnungen/M&AOQ-rz"),
            // The example of the standard.
            ("~peter/mail/台北/日本語", "~peter/mail/&U,BTFw-/&ZeVnLIqe-"),
            ("A & B", "A &- B"),
            ("&", "&-"),
            ("Счета 😀&", "&BCEERwQ1BEIEMA- &2D3eAA-&-"),
            ("", ""),
        ] {
            assert_eq!(encoded(name), form);
            assert_eq!(decoded(form), name);
        }
        for wrong in ["a&b", "&!!-", "&AOQ", "März"] {
            assert_eq!(decoded(wrong), wrong);
        }
    }
}
