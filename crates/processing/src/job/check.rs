//! Compares a page before and after the conversion.

use std::collections::HashMap;

use super::geometry::Frame;
use super::picture::Picture;
use super::viewer::{Layer, OpenFile};
use crate::error::Result;

const DPI: f32 = 100.0;
/// A smaller difference in the brightness of a color cannot be seen.
const VISIBLE: u8 = 32;

/// What is compared.
pub struct Pair<'a, 'b, 'c> {
    pub before: &'a OpenFile<'b>,
    pub after: &'a OpenFile<'c>,
    pub page: usize,
    /// The page before, as a person sees it.
    pub frame: Frame,
    /// How far the page was turned clockwise on purpose.
    pub turn: i64,
    /// The text that must still be there. Invisible text can be replaced.
    pub layer: Layer,
    /// Whether notes above the page count.
    pub is_bare: bool,
}

impl Pair<'_, '_, '_> {
    /// The reason why the page is not the same as before, if there is one.
    pub fn difference(&self) -> Result<Option<String>> {
        let Self {
            before,
            after,
            page,
            ..
        } = *self;
        let dpi = DPI.min(before.highest_resolution(page)?);
        let has_notes = !self.is_bare;
        let pictures = [
            before.render(page, dpi, 0, has_notes)?,
            after.render(page, dpi, self.turn, has_notes)?,
        ];
        match different_pixels(&pictures[0], &pictures[1]) {
            None => return Ok(Some("it would get another size".into())),
            Some(0) => {}
            Some(count) => return Ok(Some(format!("{count} points of it would look different"))),
        }
        let words = |file: &OpenFile<'_>, turn, layer| -> Result<Vec<String>> {
            let words = file.words(page, self.frame.turned(turn), layer)?;
            Ok(words.into_iter().map(|word| word.text).collect())
        };
        let words_before = words(before, 0, self.layer)?;
        let words_after = words(after, self.turn, Layer::All)?;
        let lost = lost_words(&words_before, &words_after).len();
        Ok((lost > 0).then(|| format!("it would lose {lost} words")))
    }
}

/// Returns nothing if the pictures have different sizes.
fn different_pixels(before: &Picture, after: &Picture) -> Option<usize> {
    let (before, after) = (before.clone().rgb(), after.clone().rgb());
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
        assert!(lost_words(&before, &list("two two three new one two")).is_empty());
    }
}
