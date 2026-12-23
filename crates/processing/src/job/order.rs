//! The reading order of lines with words from right to left.
//!
//! PDFium has no setting for this order. It turns the letters of such words
//! around, but not in all files: where Chrome gives the text of single Arabic
//! letters with a mark, they stay in the order in which they were drawn. Signs
//! and Latin words in such lines are often at the wrong end. The places of the
//! letters are right in all cases, so the order of these lines comes from the
//! places. Lines without a letter from right to left stay as PDFium reads them.

/// A letter with its place on the upright page. Spaces have no useful place.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Letter {
    pub unicode: char,
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    /// Where the glyph starts. Letters of one glyph have the same value.
    pub origin: f32,
    /// Distance of the line below the letter from the top of the page.
    pub baseline: f32,
    /// The size of the font.
    pub size: f32,
    /// The middle of what is painted.
    pub middle: f32,
    /// Text of an earlier recognition, over a picture.
    pub hidden: bool,
}

/// A gap between letters that is wider than this part of the font size stands
/// for a space.
pub const SPACE: f32 = 0.15;

/// Joins the parts of a line. PDFium has one direction for all letters of a page
/// that are drawn alone. On a page with gaps it can take the wrong one, and then
/// each of these letters gets a line of its own.
pub fn joined(lines: Vec<Vec<Letter>>) -> Vec<Vec<Letter>> {
    /// The parts of the font size for the same line and for the next letter.
    const LEVEL: f32 = 0.1;
    const NEAR: f32 = 0.5;
    let is_letter = |letter: &&Letter| !letter.unicode.is_whitespace();
    let mut result: Vec<Vec<Letter>> = Vec::new();
    for line in lines {
        let next = line.iter().find(is_letter);
        let last = result.last_mut().and_then(|line| {
            let place = line.iter().rposition(|letter| is_letter(&letter))?;
            line.truncate(place + 1);
            Some((line[place], line))
        });
        let (Some((last, whole)), Some(next)) = (last, next) else {
            result.push(line);
            continue;
        };
        let size = last.size.max(next.size);
        let from_right = is_right_to_left(last.unicode) || is_right_to_left(next.unicode);
        let gap = if from_right {
            last.left - next.right
        } else {
            next.left - last.right
        };
        let is_level = (last.baseline - next.baseline).abs() < LEVEL * size;
        if !is_level || gap.abs() > NEAR * size {
            result.push(line);
            continue;
        }
        if gap > SPACE * size {
            whole.push(Letter {
                unicode: ' ',
                ..last
            });
        }
        whole.extend(line);
    }
    result
}

/// A letter with the marks above and below it, or a space.
type Sign = Option<Vec<Letter>>;

/// Whether a line stands directly below the one before it. Otherwise there is a
/// gap or another column between them, and the text gets an empty line, as in
/// other programs. Nothing is known about lines that do not run across the page.
pub fn follows(last: &[Letter], next: &[Letter]) -> bool {
    /// In heights of a line. Lines of one paragraph with double spacing have a
    /// distance of about 2.5.
    const NEXT: std::ops::RangeInclusive<f32> = 0.5..=3.0;
    if !is_level(last) || !is_level(next) {
        return true;
    }
    let height = |line: &[Letter]| (line[0].bottom - line[0].top).max(line[0].size);
    let height = height(last).max(height(next));
    height <= 0.0 || NEXT.contains(&((next[0].baseline - last[0].baseline) / height))
}

/// The words of one line in reading order.
pub fn words(line: &[Letter]) -> Vec<Vec<Letter>> {
    let as_read = || {
        let words = line.split(|letter| letter.unicode.is_whitespace());
        let words = words.filter(|word| !word.is_empty());
        words.map(<[_]>::to_vec).collect()
    };
    let letters = || line.iter().map(|letter| letter.unicode);
    if !letters().any(is_right_to_left) || !is_level(line) {
        return as_read();
    }
    let mut signs = turned(by_place(line), runs_from_right(letters()));
    turn_brackets(&mut signs);
    let words = signs.split(Option::is_none).filter(|word| !word.is_empty());
    let words = words.map(|word| {
        word.iter()
            .flatten()
            .flatten()
            .copied()
            .collect::<Vec<Letter>>()
    });
    words.collect()
}

/// Whether a line with these letters is read from right to left.
pub fn runs_from_right(line: impl Iterator<Item = char> + Clone) -> bool {
    let from_right = line.clone().filter(|letter| is_right_to_left(*letter));
    let from_left = line.filter(|letter| is_strong_left(*letter));
    let from_right = from_right.count();
    from_right > 0 && from_right >= from_left.count()
}

/// The letters of a word from left to right, as a program draws them. Each
/// letter keeps its marks. `from_right` is the direction of the whole line.
/// Viewers read by place, so a word in its reading order would come out
/// reversed.
pub fn as_drawn(word: &str, from_right: bool) -> Vec<String> {
    let mut signs: Vec<Sign> = Vec::new();
    for unicode in word.chars() {
        let letter = Letter {
            unicode,
            ..Letter::default()
        };
        match signs.last_mut() {
            Some(Some(sign)) if is_mark(unicode) => sign.push(letter),
            _ => signs.push(Some(vec![letter])),
        }
    }
    let signs = turned(signs, from_right).into_iter().flatten();
    let text = |sign: Vec<Letter>| sign.iter().map(|letter| letter.unicode).collect();
    signs.map(text).collect()
}

/// Changes the order from the place to the reading order, or back.
fn turned(signs: Vec<Sign>, from_right: bool) -> Vec<Sign> {
    if from_right {
        read_from_right(signs)
    } else {
        read_from_left(signs)
    }
}

/// Letters of a line that stands on its side would have no order from left to
/// right.
fn is_level(line: &[Letter]) -> bool {
    let first = line[0];
    let mut letters = line.iter();
    letters.all(|letter| (letter.baseline - first.baseline).abs() < first.size)
}

/// The signs from left to right.
fn by_place(line: &[Letter]) -> Vec<Sign> {
    let mut glyphs: Vec<Vec<Letter>> = Vec::new();
    for letter in line.iter().filter(|letter| !letter.unicode.is_whitespace()) {
        match glyphs.last_mut() {
            Some(glyph) if glyph[0].origin == letter.origin => glyph.push(*letter),
            _ => glyphs.push(vec![*letter]),
        }
    }
    // A glyph can stand for several letters, such as lam with alef, or a letter
    // with its marks. PDFium gives each of them a part of its width.
    for glyph in &mut glyphs {
        glyph.sort_by(|a, b| (a.left + a.right).total_cmp(&(b.left + b.right)));
        if glyph.iter().any(|letter| is_right_to_left(letter.unicode)) {
            glyph.reverse();
        }
    }
    let is_only_mark = |glyph: &Vec<Letter>| is_mark(glyph[0].unicode);
    let (marks, mut bases): (Vec<_>, Vec<_>) = glyphs.into_iter().partition(is_only_mark);
    bases.sort_by(|a, b| left(a).total_cmp(&left(b)));
    // A mark with a glyph of its own belongs to the letter above or below it.
    for mark in marks {
        let middle = mark[0].middle;
        let distance = |glyph: &[Letter]| {
            let outside = (left(glyph) - middle).max(middle - right(glyph));
            outside.max(0.0)
        };
        let nearest = bases.iter_mut();
        let nearest = nearest.min_by(|a, b| distance(a).total_cmp(&distance(b)));
        if let Some(glyph) = nearest {
            glyph.extend(mark);
        }
    }
    let mut signs: Vec<Sign> = Vec::new();
    let mut end = f32::INFINITY;
    for glyph in bases {
        // For some letters PDFium gives only the edge of the ink. White space
        // that belongs to the glyph, as before an alef, is no gap.
        let start = left(&glyph).min(glyph[0].origin);
        if start - end > SPACE * glyph[0].size {
            signs.push(None);
        }
        end = right(&glyph);
        signs.push(Some(glyph));
    }
    signs
}

/// The edges of a glyph without the marks that were added to it.
fn left(glyph: &[Letter]) -> f32 {
    own(glyph)
        .map(|letter| letter.left)
        .fold(f32::INFINITY, f32::min)
}

fn right(glyph: &[Letter]) -> f32 {
    own(glyph)
        .map(|letter| letter.right)
        .fold(f32::NEG_INFINITY, f32::max)
}

fn own(glyph: &[Letter]) -> impl Iterator<Item = &Letter> {
    glyph
        .iter()
        .filter(|letter| letter.origin == glyph[0].origin)
}

fn first(sign: &Sign) -> char {
    sign.as_ref().map_or(' ', |letters| letters[0].unicode)
}

/// Parts from right to left inside a line from left to right.
fn read_from_left(mut signs: Vec<Sign>) -> Vec<Sign> {
    let mut result = Vec::new();
    while let Some(start) = signs.iter().position(|sign| is_right_to_left(first(sign))) {
        let mut rest = signs.split_off(start);
        result.append(&mut signs);
        let is_latin = |sign: &Sign| is_strong_left(first(sign));
        let limit = rest.iter().position(is_latin).unwrap_or(rest.len());
        let last = rest[..limit]
            .iter()
            .rposition(|sign| is_right_to_left(first(sign)));
        signs = rest.split_off(last.unwrap_or(0) + 1);
        result.extend(read_from_right(rest));
    }
    result.append(&mut signs);
    result
}

/// Numbers and Latin words inside a line from right to left run from left to
/// right.
fn read_from_right(mut signs: Vec<Sign>) -> Vec<Sign> {
    signs.reverse();
    let mut result: Vec<Sign> = Vec::new();
    let mut is_arabic = false;
    let mut at = 0;
    while at < signs.len() {
        let letter = first(&signs[at]);
        if !letter.is_alphanumeric() || is_right_to_left(letter) {
            if is_right_to_left(letter) {
                is_arabic = !matches!(u32::from(letter), 0x590..=0x5ff | 0xfb1d..=0xfb4f);
            }
            result.push(signs[at].clone());
            at += 1;
            continue;
        }
        // The run ends before the next letter from right to left. A run of
        // numbers ends at a space, and at most signs.
        let rest = &signs[at..];
        let limit = rest.iter().position(|sign| is_right_to_left(first(sign)));
        let rest = &rest[..limit.unwrap_or(rest.len())];
        let last_latin = rest.iter().rposition(|sign| is_strong_left(first(sign)));
        let end = last_latin.unwrap_or_else(|| {
            let joins = |sign: char| {
                matches!(sign, '.' | ',' | ':' | '/' | '\u{66b}' | '\u{66c}')
                    || (matches!(sign, '-' | '+') && !is_arabic)
            };
            let mut end = 0;
            while let Some(next) = rest.get(end + 1).map(first) {
                let after = rest.get(end + 2).map(first);
                if next.is_numeric() {
                    end += 1;
                } else if joins(next) && after.is_some_and(char::is_numeric) {
                    end += 2;
                } else {
                    break;
                }
            }
            end
        });
        result.extend(rest[..=end].iter().rev().cloned());
        at += end + 1;
    }
    result
}

/// A bracket in a line from right to left can have the letter of its look or
/// the letter of its meaning. If the first one closes, it is the look.
fn turn_brackets(signs: &mut [Sign]) {
    const PAIRS: [(char, char); 4] = [('(', ')'), ('[', ']'), ('{', '}'), ('\u{ab}', '\u{bb}')];
    for (open, close) in PAIRS {
        let is_bracket = |sign: &&mut Sign| [open, close].contains(&first(sign));
        let mut brackets = signs.iter_mut().filter(is_bracket).flatten().peekable();
        if brackets.peek().is_some_and(|sign| sign[0].unicode == close) {
            for sign in brackets {
                let is_open = sign[0].unicode == open;
                sign[0].unicode = if is_open { close } else { open };
            }
        }
    }
}

/// Marks above and below a letter.
pub fn is_mark(letter: char) -> bool {
    matches!(u32::from(letter), 0x300..=0x36f | 0x591..=0x5bd | 0x5bf | 0x5c1..=0x5c2
        | 0x5c4..=0x5c5 | 0x5c7 | 0x610..=0x61a | 0x64b..=0x65f | 0x670 | 0x6d6..=0x6dc
        | 0x6df..=0x6e4 | 0x6e7..=0x6e8 | 0x6ea..=0x6ed | 0x8d3..=0x8ff | 0xfb1e)
}

/// Letters of Hebrew, Arabic and the scripts beside them. Their digits and
/// marks are not letters.
fn is_right_to_left(letter: char) -> bool {
    letter.is_alphabetic()
        && !is_mark(letter)
        && matches!(u32::from(letter), 0x590..=0x8ff | 0xfb1d..=0xfdff | 0xfe70..=0xfefc
            | 0x10800..=0x10fff | 0x1e800..=0x1efff)
}

fn is_strong_left(letter: char) -> bool {
    letter.is_alphabetic() && !is_right_to_left(letter) && !is_mark(letter)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Letters from left to right on the page, each one point wide.
    fn drawn(letters: &str) -> Vec<Letter> {
        let mut left = 0.0;
        let mut place = |unicode| {
            let width = if is_mark(unicode) { 0.0 } else { 1.0 };
            let letter = Letter {
                unicode,
                left,
                top: 0.0,
                right: left + width,
                bottom: 2.0,
                origin: left,
                baseline: 1.5,
                size: 2.0,
                middle: left + width / 2.0,
                hidden: false,
            };
            left += width;
            letter
        };
        letters.chars().map(&mut place).collect()
    }

    fn read(line: &[Letter]) -> String {
        let words = words(line).into_iter();
        let words = words.map(|word| word.iter().map(|letter| letter.unicode).collect());
        words.collect::<Vec<String>>().join(" ")
    }

    #[test]
    fn a_line_break_inside_of_a_line_is_removed() {
        let part = |text: &str, left: f32, baseline: f32| -> Vec<Letter> {
            let mut letters = drawn(text);
            for letter in &mut letters {
                letter.left += left;
                letter.right += left;
                letter.baseline = baseline;
            }
            letters
        };
        let text = |lines: Vec<Vec<Letter>>| -> Vec<String> {
            let text = |line: &Vec<Letter>| line.iter().map(|letter| letter.unicode).collect();
            joined(lines).iter().map(text).collect()
        };
        let next = |left, baseline| text(vec![part("a ", 0.0, 5.0), part("b", left, baseline)]);
        assert_eq!(next(1.0, 5.0), ["ab"]);
        assert_eq!(next(1.8, 5.0), ["a b"]);
        // Another column, the next line, and letters from top to bottom.
        assert_eq!(next(4.0, 5.0), ["a", "b"]);
        assert_eq!(next(0.0, 8.0), ["a", "b"]);
        assert_eq!(next(1.0, 7.0), ["a", "b"]);
        // The second letter from right to left is on the left side.
        let lines = vec![part("\u{5d0}", 5.0, 5.0), part("\u{5d1}", 4.0, 5.0)];
        assert_eq!(text(lines), ["\u{5d0}\u{5d1}"]);
        let lines = vec![part("a", 0.0, 5.0), Vec::new(), part("b", 1.0, 5.0)];
        assert_eq!(text(lines), ["a", "", "b"]);
    }

    #[test]
    fn a_large_gap_and_a_new_column_are_no_next_line() {
        let line = |baseline: f32| -> Vec<Letter> {
            let mut letters = drawn("line");
            for letter in &mut letters {
                letter.top = baseline - 1.5;
                letter.bottom = baseline + 0.5;
                letter.baseline = baseline;
            }
            letters
        };
        let is_next = |baseline| follows(&line(20.0), &line(baseline));
        assert!(is_next(22.4) && is_next(25.0));
        assert!(!is_next(27.0) && !is_next(20.0) && !is_next(4.0));
        // Letters from top to bottom.
        let mut turned = line(20.0);
        for (index, letter) in (0_u8..).zip(&mut turned) {
            letter.baseline += 2.0 * f32::from(index);
        }
        assert!(follows(&turned, &turned));
    }

    #[test]
    fn a_word_from_right_to_left_is_read_from_the_right() {
        // The same word, once drawn from the left and once from the right.
        let mut line = drawn("\u{629}\u{642}\u{634}");
        assert_eq!(read(&line), "\u{634}\u{642}\u{629}");
        line.reverse();
        assert_eq!(read(&line), "\u{634}\u{642}\u{629}");
    }

    #[test]
    fn numbers_and_latin_words_run_from_left_to_right() {
        assert_eq!(read(&drawn(",12.5 \u{5d1}\u{5d0}")), "\u{5d0}\u{5d1} 12.5,");
        assert_eq!(read(&drawn("26 12 \u{5d0}")), "\u{5d0} 12 26");
        assert_eq!(
            read(&drawn("\u{5d1} Tom & Co. 7 \u{5d0}\u{5d0}\u{5d0}\u{5d0}")),
            "\u{5d0}\u{5d0}\u{5d0}\u{5d0} Tom & Co. 7 \u{5d1}"
        );
    }

    #[test]
    fn a_hyphen_joins_numbers_in_hebrew_but_not_in_arabic() {
        assert_eq!(read(&drawn("49-30 \u{5d0}")), "\u{5d0} 49-30");
        assert_eq!(read(&drawn("30-49 \u{628}")), "\u{628} 49-30");
    }

    #[test]
    fn a_line_from_left_to_right_keeps_its_order() {
        assert_eq!(read(&drawn("Nr. 12, ok")), "Nr. 12, ok");
        assert_eq!(
            read(&drawn("See \u{5d1}\u{5d0} (4).")),
            "See \u{5d0}\u{5d1} (4)."
        );
    }

    #[test]
    fn brackets_open_before_they_close() {
        let logical = "\u{5d0} (12) \u{5d1}";
        assert_eq!(read(&drawn("\u{5d1} (12) \u{5d0}")), logical);
        assert_eq!(read(&drawn("\u{5d1} )12( \u{5d0}")), logical);
    }

    #[test]
    fn letters_of_one_glyph_are_ordered_by_their_part_of_it() {
        let mut line = drawn("\u{627}\u{644}\u{645}");
        line[1].origin = line[0].origin;
        assert_eq!(read(&line), "\u{645}\u{644}\u{627}");
        line.swap(0, 1);
        assert_eq!(read(&line), "\u{645}\u{644}\u{627}");
    }

    #[test]
    fn white_space_inside_a_glyph_is_no_gap() {
        let mut line = drawn("\u{62a}\u{627}\u{641}");
        line[1].left += 0.5;
        assert_eq!(read(&line), "\u{641}\u{627}\u{62a}");
        line[1].origin += 0.5;
        assert_eq!(read(&line), "\u{641}\u{627} \u{62a}");
    }

    #[test]
    fn what_is_drawn_reads_like_the_word() {
        let words = [
            ("\u{5d0}\u{5d1}.", true, ".\u{5d1}\u{5d0}"),
            ("(\u{5d0}\u{5d1}", true, "\u{5d1}\u{5d0}("),
            ("42)", true, ")42"),
            ("12.05.2026", true, "12.05.2026"),
            ("Street", true, "Street"),
            ("(\u{5d0}\u{5d1}),", false, "(\u{5d1}\u{5d0}),"),
            ("caf\u{e9}", false, "caf\u{e9}"),
        ];
        for (word, from_right, on_the_page) in words {
            assert_eq!(as_drawn(word, from_right).concat(), on_the_page);
        }
        // A mark stays with its letter.
        let drawn = as_drawn("\u{643}\u{64e}\u{628}", true);
        assert_eq!(drawn, ["\u{628}", "\u{643}\u{64e}"]);
    }

    #[test]
    fn a_mark_follows_its_letter() {
        let mut line = drawn("\u{628}\u{643}\u{64e}");
        line[2].middle = 0.4;
        assert_eq!(read(&line), "\u{643}\u{628}\u{64e}");
    }
}
