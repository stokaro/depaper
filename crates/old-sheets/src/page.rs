//! How a sheet is printed ([MS-XLS] 2.4.257 `Setup` and the records beside it).

use crate::record::{Fields, Record};

#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    /// The number of a size of paper, for example 9 for A4. Nothing if nobody
    /// chose one.
    pub paper: Option<u16>,
    pub is_landscape: bool,
    /// In percent.
    pub scale: u16,
    /// The number of pages beside and below each other. 0 is for any number.
    pub fit: Option<(u16, u16)>,
    /// The number on the first page.
    pub first_number: Option<i16>,
    /// The pages go to the right first, and then down.
    pub is_right_first: bool,
    /// In inches: left, right, top, bottom, and the places of header and footer.
    pub margins: [f64; 6],
    pub is_centered: [bool; 2],
    pub has_grid: bool,
    pub has_headings: bool,
    pub headers: Headers,
    /// Rows and columns, counted from 0, that begin a new page.
    pub row_breaks: Vec<u16>,
    pub column_breaks: Vec<u16>,
}

/// The texts at the top and at the bottom of the pages, with the codes of Excel
/// in them, for example `&P` for the number of the page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Headers {
    pub all: [String; 2],
    /// For the pages with an even number, if they have others.
    pub even: Option<[String; 2]>,
    pub first: Option<[String; 2]>,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            paper: None,
            is_landscape: false,
            scale: 100,
            fit: None,
            first_number: None,
            is_right_first: false,
            margins: [0.75, 0.75, 1.0, 1.0, 0.5, 0.5],
            is_centered: [false; 2],
            has_grid: false,
            has_headings: false,
            headers: Headers::default(),
            row_breaks: Vec::new(),
            column_breaks: Vec::new(),
        }
    }
}

/// Reads the records of one sheet. The pages do not depend on their order.
#[derive(Default)]
pub struct Reader {
    page: Page,
    /// The numbers of pages count only together with a flag in another record.
    pages: (u16, u16),
    is_fitted: bool,
}

impl Reader {
    /// Whether the record is about the page. A record that is too short counts,
    /// and changes nothing.
    pub fn read(&mut self, record: &Record<'_>) -> bool {
        let page = &mut self.page;
        let mut fields = record.fields();
        let is_on = |mut fields: Fields<'_>| fields.u16().is_some_and(|value| value != 0);
        match record.kind {
            // An empty record is an empty text.
            0x0014 | 0x0015 => {
                let place = usize::from(record.kind - 0x0014);
                page.headers.all[place] = fields.text().unwrap_or_default();
            }
            0x001a => page.column_breaks = breaks(fields),
            0x001b => page.row_breaks = breaks(fields),
            0x0026..=0x0029 => {
                let place = usize::from(record.kind - 0x0026);
                set_margin(&mut page.margins[place], fields.f64());
            }
            0x002a => page.has_headings = is_on(fields),
            0x002b => page.has_grid = is_on(fields),
            0x0081 => self.is_fitted = fields.u16().is_some_and(|flags| flags & 0x0100 != 0),
            0x0083 | 0x0084 => {
                let place = usize::from(record.kind - 0x0083);
                page.is_centered[place] = is_on(fields);
            }
            0x00a1 => {
                self.setup(fields);
            }
            0x089c => {
                self.other_headers(fields);
            }
            _ => return false,
        }
        true
    }

    pub fn finish(self) -> Page {
        Page {
            fit: self.is_fitted.then_some(self.pages),
            ..self.page
        }
    }

    fn setup(&mut self, mut fields: Fields<'_>) -> Option<()> {
        let [paper, scale, first, right, down, flags] = fields.u16s()?;
        let page = &mut self.page;
        self.pages = (right, down);
        page.is_right_first = flags & 0x01 != 0;
        page.first_number = (flags & 0x80 != 0).then_some(first.cast_signed());
        // The file was never near a printer, and these values are by accident.
        let has_printer = flags & 0x04 == 0;
        if has_printer {
            page.paper = Some(paper).filter(|paper| *paper > 0);
            page.is_landscape = flags & 0x42 == 0;
            if (10..=400).contains(&scale) {
                page.scale = scale;
            }
        }
        // The two numbers about the quality of the print.
        fields.take(4)?;
        set_margin(&mut page.margins[4], fields.f64());
        set_margin(&mut page.margins[5], fields.f64());
        Some(())
    }

    /// Excel 2007 and later write these texts beside the first ones
    /// ([MS-XLS] 2.4.137 `HeaderFooter`).
    fn other_headers(&mut self, mut fields: Fields<'_>) -> Option<()> {
        fields.take(12)?;
        // For one view of the sheet, and not for the sheet.
        if fields.take(16)?.iter().any(|byte| *byte != 0) {
            return None;
        }
        let [flags, lengths @ ..]: [u16; 5] = fields.u16s()?;
        let mut texts = lengths.map(|length| match length {
            0 => String::new(),
            _ => fields.text().unwrap_or_default(),
        });
        let [even, even_foot, first, first_foot] = texts.each_mut().map(std::mem::take);
        let headers = &mut self.page.headers;
        headers.even = (flags & 1 != 0).then_some([even, even_foot]);
        headers.first = (flags & 2 != 0).then_some([first, first_foot]);
        Some(())
    }
}

/// A damaged number changes nothing.
fn set_margin(margin: &mut f64, value: Option<f64>) {
    if let Some(value) = value.filter(|value| (0.0..50.0).contains(value)) {
        *margin = value;
    }
}

fn breaks(mut fields: Fields<'_>) -> Vec<u16> {
    let count = fields.u16().unwrap_or_default();
    let places = (0..count).map_while(|_| fields.u16s().map(|[place, _, _]| place));
    places.filter(|place| *place > 0).collect()
}
