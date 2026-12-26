//! The lines of a cell and the space that they need.
//!
//! The file has the height of each row, as the program that wrote it needed it
//! for its own letters. The lines here are a little higher.

use gridcraft_model::Style;
use gridcraft_pdf::{Font, text_width};

use crate::looks::PIXEL;

/// The space of a line, for letters with a height of 1.
const LINE: f32 = 1.2;
/// The free space above and below, or left and right, in points.
const EDGE: f64 = 4.0 * PIXEL;
/// Letters do not become smaller than this part of their size.
const LEAST: f32 = 0.9;
/// More of a cell is not on any page.
const MOST_LINES: usize = 1_000;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fit {
    /// Smaller letters, in tenths of a point.
    pub size: Option<u16>,
    /// The height that the row needs, in points. A row can keep a smaller one if
    /// the text has only one line.
    pub height: f64,
}

pub fn fit(text: &str, style: &Style, width: f64, room: Option<f64>) -> Fit {
    if style.align.rotation != 0 {
        return Fit::default();
    }
    let size = style.font.size;
    let height = |lines: usize, size: f32| lines as f64 * f64::from(size * LINE) + EDGE / 2.0;
    let count = |size: f32| {
        if style.align.wrap {
            lines(text, style, size, width - EDGE)
        } else {
            1
        }
    };
    let all = count(size);
    let needed = height(all, size);
    let Some(room) = room else {
        return Fit {
            size: None,
            height: needed,
        };
    };
    if all <= 1 {
        return Fit::default();
    }
    if needed <= room {
        return Fit {
            size: None,
            height: needed,
        };
    }
    // The largest letters with which these lines fit.
    let smaller = ((room - EDGE / 2.0) / (all as f64 * f64::from(LINE))) as f32;
    let smaller = (smaller * 10.0).floor() / 10.0;
    if smaller >= size * LEAST {
        return Fit {
            size: Some((smaller * 10.0).round() as u16),
            height: room,
        };
    }
    Fit {
        size: None,
        height: needed,
    }
}

/// The number of lines in a cell with this width.
fn lines(text: &str, style: &Style, size: f32, width: f64) -> usize {
    let family = Font::family_for(&style.font.name);
    let font = Font::styled(family, style.font.bold, style.font.italic);
    let long = |text: &str| f64::from(text_width(font, size, text));
    let space = long(" ");
    let width = width.max(f64::from(size));
    let mut count = 0;
    for line in text.split('\n') {
        count += 1;
        let mut used = 0.0;
        for word in line.split(' ') {
            let word = long(word);
            if used > 0.0 && used + space + word > width {
                count += 1;
                used = 0.0;
            }
            if used > 0.0 {
                used += space;
            }
            // A long word goes on in the next line.
            let more = (word / width).ceil().max(1.0) - 1.0;
            count += more as usize;
            used += word - more * width;
        }
        if count >= MOST_LINES {
            return MOST_LINES;
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style(wrap: bool) -> Style {
        let mut style = Style::default();
        style.font.name = "Liberation Sans".into();
        style.font.size = 10.0;
        style.align.wrap = wrap;
        style
    }

    #[test]
    fn letters_become_a_little_smaller_before_the_row_grows() {
        let text = "one\ntwo\nthree";
        assert_eq!(fit(text, &style(false), 100.0, Some(12.8)), Fit::default());
        // LibreOffice needs 35.2 points for these lines.
        let close = fit(text, &style(true), 100.0, Some(35.2));
        assert_eq!((close.size, close.height), (Some(93), 35.2));
        let low = fit(text, &style(true), 100.0, Some(12.8));
        assert_eq!((low.size, low.height), (None, 37.5));
        assert_eq!(fit(text, &style(true), 100.0, None).height, 37.5);
    }

    #[test]
    fn words_go_to_the_next_line() {
        let style = style(true);
        let count = |text: &str, width: f64| lines(text, &style, 10.0, width);
        assert_eq!(count("one two", 100.0), 1);
        assert_eq!(count("one two", 20.0), 2);
        assert_eq!(count("", 20.0), 1);
        assert_eq!(count("iiiiiiiiii", 10.0), 3);
        assert_eq!(count(&"a ".repeat(100_000), 5.0), MOST_LINES);
    }
}
