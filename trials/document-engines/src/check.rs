//! Compares a page before and after the conversion.

use std::collections::HashMap;

use crate::Result;
use crate::geometry::Frame;
use crate::picture::Picture;
use crate::viewer::OpenFile;

const DPI: f32 = 100.0;
/// A smaller difference in the brightness of a color cannot be seen.
const VISIBLE: u8 = 32;

/// The reason why a kept page is not the same as before, if there is one.
/// `frame` belongs to the page before, and `turn` says how far it was turned
/// clockwise on purpose.
pub fn difference(
    before: &OpenFile,
    after: &OpenFile,
    page: usize,
    frame: Frame,
    turn: i64,
) -> Result<Option<String>> {
    let dpi = DPI.min(before.highest_resolution(page)?);
    let pictures = [
        before.render(page, dpi)?,
        after.render_turned(page, dpi, turn)?,
    ];
    match different_pixels(&pictures[0], &pictures[1]) {
        None => return Ok(Some("it would get another size".into())),
        Some(0) => {}
        Some(count) => return Ok(Some(format!("{count} points of it would look different"))),
    }
    let words = |file: &OpenFile, turn: i64| -> Result<Vec<String>> {
        let turn = (frame.turn + turn) % 360;
        let words = file.words(page, Frame { turn, ..frame }, None)?;
        Ok(words.into_iter().map(|word| word.text).collect())
    };
    let (words_before, words_after) = (words(before, 0)?, words(after, turn)?);
    let lost = lost_words(&words_before, &words_after);
    if lost.is_empty() {
        Ok(None)
    } else {
        let count = lost.len();
        Ok(Some(format!("it would lose {count} words: {}", lost[0])))
    }
}

/// Returns nothing if the pictures have different sizes.
fn different_pixels(before: &Picture, after: &Picture) -> Option<usize> {
    let (before, after) = (before.rgb(), after.rgb());
    if before.dimensions() != after.dimensions() {
        return None;
    }
    let differs = |(a, b): (&image::Rgb<u8>, &image::Rgb<u8>)| {
        let mut channels = a.0.iter().zip(b.0);
        channels.any(|(a, b)| a.abs_diff(b) > VISIBLE)
    };
    let pixels = before.pixels().zip(after.pixels());
    Some(pixels.filter(|pair| differs(*pair)).count())
}

/// The words that are more often in the first list than in the second one.
pub fn lost_words<'a>(before: &'a [String], after: &[String]) -> Vec<&'a str> {
    let mut left: HashMap<&str, usize> = HashMap::new();
    for word in after {
        *left.entry(word).or_default() += 1;
    }
    let mut lost = Vec::new();
    for word in before {
        match left.get_mut(word.as_str()) {
            Some(count) if *count > 0 => *count -= 1,
            _ => lost.push(word.as_str()),
        }
    }
    lost
}

#[cfg(test)]
mod tests {
    use super::lost_words;

    #[test]
    fn a_word_that_is_there_less_often_is_lost() {
        let list = |words: &str| words.split(' ').map(str::to_owned).collect::<Vec<_>>();
        let before = list("one two two three");
        assert_eq!(lost_words(&before, &list("three two one")), ["two"]);
        assert!(lost_words(&before, &list("two three new one two")).is_empty());
    }
}
