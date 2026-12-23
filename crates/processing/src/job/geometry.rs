//! Places on a page.
//!
//! Everything that a person sees is measured in points from the top left
//! corner of the upright page. A PDF measures from the bottom left corner, can
//! be turned, and can have an area that is cut off.

pub const POINTS_PER_INCH: f32 = 72.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Word {
    /// The same word with other units.
    pub fn scaled(self, factor: f32) -> Self {
        Self {
            text: self.text,
            left: self.left * factor,
            top: self.top * factor,
            right: self.right * factor,
            bottom: self.bottom * factor,
        }
    }
}

/// The visible area of a PDF page and its rotation mark.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub left: f32,
    pub bottom: f32,
    pub right: f32,
    pub top: f32,
    /// 0, 90, 180 or 270 degrees, clockwise.
    pub turn: i64,
}

impl Frame {
    /// Width and height of the page as a person sees it.
    pub fn size(&self) -> (f32, f32) {
        let (width, height) = (self.right - self.left, self.top - self.bottom);
        if self.turn % 180 == 0 {
            (width, height)
        } else {
            (height, width)
        }
    }

    /// The same page with a further clockwise turn.
    pub fn turned(self, degrees: i64) -> Self {
        let turn = (self.turn + degrees).rem_euclid(360);
        Self { turn, ..self }
    }

    /// The same page with other units.
    pub fn scaled(self, factor: f32) -> Self {
        Self {
            left: self.left * factor,
            bottom: self.bottom * factor,
            right: self.right * factor,
            top: self.top * factor,
            turn: self.turn,
        }
    }

    pub fn area(&self) -> [f32; 4] {
        [self.left, self.bottom, self.right, self.top]
    }

    /// From the coordinates of the PDF to the upright page.
    pub fn to_upright(self, x: f32, y: f32) -> (f32, f32) {
        match self.turn {
            90 => (y - self.bottom, x - self.left),
            180 => (self.right - x, y - self.bottom),
            270 => (self.top - y, self.right - x),
            _ => (x - self.left, self.top - y),
        }
    }

    /// The matrix from the upright page, measured from its bottom left corner,
    /// to the coordinates of the PDF.
    pub fn matrix(&self) -> [f32; 6] {
        match self.turn {
            90 => [0.0, 1.0, -1.0, 0.0, self.right, self.bottom],
            180 => [-1.0, 0.0, 0.0, -1.0, self.right, self.top],
            270 => [0.0, -1.0, 1.0, 0.0, self.left, self.top],
            _ => [1.0, 0.0, 0.0, 1.0, self.left, self.bottom],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_survives_the_way_to_the_upright_page_and_back() {
        for turn in [0, 90, 180, 270] {
            let frame = Frame {
                left: 10.0,
                bottom: 20.0,
                right: 110.0,
                top: 320.0,
                turn,
            };
            let (x, y) = frame.to_upright(30.0, 50.0);
            let from_bottom = frame.size().1 - y;
            let [a, b, c, d, e, f] = frame.matrix();
            assert_eq!(a * x + c * from_bottom + e, 30.0, "turn {turn}");
            assert_eq!(b * x + d * from_bottom + f, 50.0, "turn {turn}");
        }
    }
}
