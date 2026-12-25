//! The signs of lists in the own fonts of office programs.

/// OpenSymbol and StarSymbol have their signs at private places, where another
/// font has nothing. This is the same sign at its public place.
pub fn usual(sign: &str) -> &str {
    let Some(first) = sign.chars().next() else {
        return "";
    };
    match first {
        '\u{e006}' => "→",
        '\u{e007}' => "✓",
        '\u{e008}' => "●",
        '\u{e009}' => "○",
        '\u{e00a}' => "■",
        '\u{e00b}' => "❒",
        '\u{e00c}' => "◆",
        '\u{e00d}' => "❖",
        '\u{e00e}' => "♦",
        '\u{e00f}' => "⓿",
        '\u{e010}' => "⓪",
        _ => sign,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_private_sign_becomes_a_public_one() {
        assert_eq!(usual("\u{e00a}"), "■");
        assert_eq!(usual("•"), "•");
        assert_eq!(usual(""), "");
    }
}
