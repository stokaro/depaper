//! Texts that people read: titles, bookmarks and notes.

/// A text in UTF-16 or UTF-8 with its mark, else in the encoding of PDF.
pub fn decode_text(data: &[u8]) -> String {
    let text = match data {
        [0xfe, 0xff, rest @ ..] => {
            let units = rest.chunks(2).map(|pair| match pair {
                [high, low] => u16::from_be_bytes([*high, *low]),
                _ => 0xfffd,
            });
            let letters = char::decode_utf16(units);
            letters
                .map(|letter| letter.unwrap_or(char::REPLACEMENT_CHARACTER))
                .collect()
        }
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => data.iter().map(|byte| letter(*byte)).collect::<String>(),
    };
    text.trim_end_matches('\0').to_owned()
}

pub fn encode_text(text: &str) -> Vec<u8> {
    if text.bytes().all(|byte| matches!(byte, b' '..=b'~')) {
        return text.into();
    }
    let units = text.encode_utf16().flat_map(u16::to_be_bytes);
    [0xfe, 0xff].into_iter().chain(units).collect()
}

fn letter(byte: u8) -> char {
    const ACCENTS: [char; 8] = ['˘', 'ˇ', 'ˆ', '˙', '˝', '˛', '˚', '˜'];
    const SIGNS: [char; 33] = [
        '•', '†', '‡', '…', '—', '–', 'ƒ', '⁄', '‹', '›', '−', '‰', '„', '“', '”', '‘', '’', '‚',
        '™', 'ﬁ', 'ﬂ', 'Ł', 'Œ', 'Š', 'Ÿ', 'Ž', 'ı', 'ł', 'œ', 'š', 'ž', '\u{fffd}', '€',
    ];
    match byte {
        0x18..=0x1f => ACCENTS[usize::from(byte - 0x18)],
        0x80..=0xa0 => SIGNS[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_encodings_of_a_title_are_read() {
        assert_eq!(decode_text(b"\xfe\xff\0M\0\xfc"), "Mü");
        assert_eq!(decode_text(b"\xef\xbb\xbfM\xc3\xbc"), "Mü");
        assert_eq!(decode_text(b"M\xfc \x84 \xa0\0"), "Mü — €");
        assert_eq!(decode_text(b"\xfe\xff\0M\0"), "M\u{fffd}");
    }

    #[test]
    fn a_text_survives_the_way_to_a_file_and_back() {
        for text in ["plain (text)", "Zażółć 😀", "", "a\nb"] {
            assert_eq!(decode_text(&encode_text(text)), text);
        }
    }
}
