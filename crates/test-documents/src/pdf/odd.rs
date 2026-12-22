//! Pages with something that a converter easily loses.

use pdf_writer::types::{
    AnnotationFlags, AnnotationIcon, AnnotationType, PaintType, TextRenderingMode, TilingType,
};
use pdf_writer::writers::ColorSpace;
use pdf_writer::{Content, Finish, Name, Rect, Str, TextStr};

use super::{File, Parts, Style, area, show_picture};
use crate::sheet::Sheet;

/// Names of the two layers in the resources of a page.
const SHOWN: Name = Name(b"Shown");
const HIDDEN: Name = Name(b"Hidden");

impl File {
    /// Writes the lists of the file before its pages, so that they survive when
    /// the end of the file is lost.
    pub fn with_lists_first(title: &'static str, count: usize) -> Self {
        let mut file = Self::new(title);
        file.reserved = (0..count).map(|_| file.id()).collect();
        file.pdf
            .pages(file.tree)
            .count(count as i32)
            .kids(file.reserved.iter().copied());
        file.pdf.catalog(file.catalog).pages(file.tree);
        file
    }

    /// Adds a page where invisible text moves the visible text after it. In
    /// each pair of runs the first one is invisible. A pair stands in one line,
    /// or in two lines with the distance `leading`.
    pub fn hidden_text_page(&mut self, sheet: &Sheet, leading: f32) {
        let mut content = Content::new();
        for [hidden, visible] in sheet.runs.as_chunks::<2>().0 {
            let index = usize::from(hidden.typeface == crate::sheet::Typeface::Serif);
            let is_one_line = hidden.baseline == visible.baseline;
            let space = if is_one_line { " " } else { "" };
            let texts = [format!("{}{space}", hidden.text), visible.text.clone()];
            let [hidden_text, text] = texts.map(|text| self.embedded[index].codes(&text));
            content.begin_text();
            content.set_font(Name([b"Sans".as_slice(), b"Serif"][index]), hidden.size);
            content.set_leading(leading);
            let first = if is_one_line { 0.0 } else { leading };
            content.next_line(hidden.left, sheet.height - hidden.baseline + first);
            content.set_text_rendering_mode(TextRenderingMode::Invisible);
            if is_one_line {
                content.show(Str(&hidden_text));
            } else {
                content.next_line_show(Str(&hidden_text));
            }
            content.set_text_rendering_mode(TextRenderingMode::Fill);
            if is_one_line {
                content.show(Str(&text));
            } else {
                content.next_line_show(Str(&text));
            }
            content.end_text();
        }
        self.page(area(sheet), content, Parts::default());
    }

    /// Adds a page whose units are two points long.
    pub fn large_unit_page(&mut self, sheet: &Sheet) {
        const UNIT: f32 = 2.0;
        let mut content = Content::new();
        content.transform([1.0 / UNIT, 0.0, 0.0, 1.0 / UNIT, 0.0, 0.0]);
        self.draw(&mut content, sheet, Style::Embedded);
        let parts = Parts {
            unit: Some(UNIT),
            ..Parts::default()
        };
        let media = Rect::new(0.0, 0.0, sheet.width / UNIT, sheet.height / UNIT);
        self.page(media, content, parts);
    }

    /// Adds a page that gets its size from the list of pages.
    pub fn page_without_size(&mut self, sheet: &Sheet) {
        self.common_size = Some(area(sheet));
        let mut content = Content::new();
        self.draw(&mut content, sheet, Style::Embedded);
        let parts = Parts {
            has_no_size: true,
            ..Parts::default()
        };
        self.page(area(sheet), content, parts);
    }

    /// Adds a page with a picture and a text in a layer that is switched off,
    /// and a text in a layer that is switched on.
    pub fn layers_page(&mut self, sheet: &Sheet, shown: &Sheet, hidden: &Sheet) {
        let (on, off, picture) = (self.id(), self.id(), self.id());
        for (id, name) in [(on, "Shown"), (off, "Hidden")] {
            let mut layer = self.pdf.indirect(id).dict();
            layer.pair(Name(b"Type"), Name(b"OCG"));
            layer.pair(Name(b"Name"), TextStr(name));
        }
        self.layers = Some([on, off]);
        let mut writer = self.pdf.image_xobject(picture, &[220, 30, 30]);
        writer.width(1).height(1).bits_per_component(8);
        writer.color_space().device_rgb();
        writer.pair(Name(b"OC"), off);
        writer.finish();
        let mut content = Content::new();
        self.draw(&mut content, sheet, Style::Embedded);
        let place = Rect::new(60.0, 100.0, 360.0, 200.0);
        show_picture(&mut content, "Hidden", place);
        for (name, sheet) in [(SHOWN, shown), (HIDDEN, hidden)] {
            let mark = content.begin_marked_content_with_properties(Name(b"OC"));
            mark.properties_named(name);
            self.draw(&mut content, sheet, Style::Embedded);
            content.end_marked_content();
        }
        let parts = Parts {
            pictures: vec![("Hidden", picture)],
            layers: Some([on, off]),
            ..Parts::default()
        };
        self.page(area(sheet), content, parts);
    }

    /// Adds a page with an error between the lines of its content. Viewers go
    /// on after it.
    pub fn page_with_error(&mut self, sheet: &Sheet, error: &[u8]) {
        let mut bytes = Vec::new();
        for (index, run) in sheet.runs.iter().enumerate() {
            let mut line = Sheet::blank((sheet.width, sheet.height));
            line.runs.push(run.clone());
            let mut content = Content::new();
            self.draw_text(&mut content, &line, Style::Embedded);
            bytes.extend_from_slice(&content.finish());
            if index == 0 {
                bytes.push(b'\n');
                bytes.extend(error);
                bytes.push(b'\n');
            }
        }
        self.page_of_bytes(area(sheet), &bytes, Parts::default());
    }

    /// Adds a page that gives red the meaning of green.
    pub fn exchanged_colors_page(&mut self, sheet: &Sheet) {
        let mut content = Content::new();
        self.draw(&mut content, sheet, Style::Embedded);
        content.set_fill_rgb(1.0, 0.0, 0.0);
        content.rect(60.0, 60.0, 200.0, 100.0);
        content.fill_nonzero();
        let parts = Parts {
            has_exchanged_colors: true,
            ..Parts::default()
        };
        self.page(area(sheet), content, parts);
    }

    /// Adds a page with a note, a highlight and a free text without a drawing
    /// of their own, and a stamp with one.
    pub fn annotated_page(&mut self, sheet: &Sheet) {
        let ids = [(); 4].map(|()| self.id());
        let [note, highlight, free_text, stamp] = ids;
        let drawing = self.id();
        let mut annotation = self.pdf.annotation(note);
        annotation.subtype(AnnotationType::Text);
        annotation.rect(Rect::new(500.0, 760.0, 520.0, 780.0));
        annotation.contents(TextStr("Do not pay before May"));
        annotation.icon(AnnotationIcon::Note);
        annotation.flags(AnnotationFlags::PRINT);
        annotation.finish();
        let marked = Rect::new(55.0, 755.0, 300.0, 790.0);
        let mut annotation = self.pdf.annotation(highlight);
        annotation.subtype(AnnotationType::Highlight).rect(marked);
        annotation.quad_points([
            marked.x1, marked.y2, marked.x2, marked.y2, marked.x1, marked.y1, marked.x2, marked.y1,
        ]);
        annotation.color_rgb(1.0, 1.0, 0.0);
        annotation.flags(AnnotationFlags::PRINT);
        annotation.finish();
        let mut annotation = self.pdf.annotation(free_text);
        annotation.pair(Name(b"Subtype"), Name(b"FreeText"));
        annotation.rect(Rect::new(60.0, 100.0, 300.0, 130.0));
        annotation.contents(TextStr("Checked by the caretaker"));
        annotation.pair(Name(b"DA"), Str(b"/Helv 12 Tf 0 g"));
        annotation.flags(AnnotationFlags::PRINT);
        annotation.finish();
        let mut content = Content::new();
        content.set_stroke_rgb(0.0, 0.0, 0.8);
        content.set_line_width(3.0);
        content.rect(2.0, 2.0, 156.0, 36.0).stroke();
        content.begin_text();
        content.set_font(Name(b"Sans"), 20.0).next_line(20.0, 13.0);
        let text = self.embedded[0].codes("RECEIVED");
        content.show(Str(&text)).end_text();
        let content = content.finish();
        let mut form = self.pdf.form_xobject(drawing, &content);
        form.bbox(Rect::new(0.0, 0.0, 160.0, 40.0));
        form.resources()
            .fonts()
            .pair(Name(b"Sans"), self.embedded[0].id);
        form.finish();
        let mut annotation = self.pdf.annotation(stamp);
        annotation.pair(Name(b"Subtype"), Name(b"Stamp"));
        annotation.rect(Rect::new(360.0, 100.0, 520.0, 140.0));
        annotation.flags(AnnotationFlags::PRINT);
        annotation.appearance().normal().stream(drawing);
        annotation.finish();
        let mut content = Content::new();
        self.draw(&mut content, sheet, Style::Embedded);
        let parts = Parts {
            annotations: ids.into(),
            ..Parts::default()
        };
        self.page(area(sheet), content, parts);
    }

    /// Adds a drawing with many thin lines and a font that is not embedded.
    pub fn plan_page(&mut self, sheet: &Sheet) {
        let mut content = Content::new();
        content.set_stroke_rgb(0.2, 0.3, 0.7).set_line_width(0.4);
        for index in 1..60 {
            let (x, y) = (
                index as f32 * sheet.width / 60.0,
                index as f32 * sheet.height / 60.0,
            );
            content.move_to(x, 60.0).line_to(x, sheet.height - 60.0);
            content.move_to(60.0, y).line_to(sheet.width - 60.0, y);
        }
        content.stroke();
        self.draw(&mut content, sheet, Style::BaseFonts);
        self.page(area(sheet), content, Parts::default());
    }

    /// Adds a page without text that is filled with small shapes. A search for
    /// the direction of the letters takes them for text.
    pub fn pattern_page(&mut self, (width, height): (f32, f32)) {
        const STEP: f32 = 18.0;
        let pattern = self.id();
        let mut shape = Content::new();
        shape.move_to(2.0, 3.0).line_to(16.0, 3.0);
        shape.line_to(16.0, 7.0).line_to(13.0, 12.0);
        shape.line_to(11.0, 8.0).line_to(7.0, 8.0);
        shape.line_to(5.0, 12.0).line_to(2.0, 7.0);
        shape.fill_nonzero();
        let shape = shape.finish();
        let mut writer = self.pdf.tiling_pattern(pattern, &shape);
        writer.tiling_type(TilingType::ConstantSpacing);
        writer.paint_type(PaintType::Colored);
        writer.bbox(Rect::new(0.0, 0.0, STEP, STEP));
        writer.x_step(STEP).y_step(STEP);
        writer.resources().finish();
        writer.finish();
        let mut content = Content::new();
        content.set_fill_color_space(pdf_writer::types::ColorSpaceOperand::Pattern);
        content.set_fill_pattern([], Name(b"Shapes"));
        content.rect(0.0, 0.0, width, height).fill_nonzero();
        let parts = Parts {
            pattern: Some(pattern),
            ..Parts::default()
        };
        self.page(Rect::new(0.0, 0.0, width, height), content, parts);
    }
}

/// The color space of a screen, with the places of red and green exchanged.
pub(super) fn exchanged_colors(space: ColorSpace) {
    const RED: [f32; 3] = [0.4124, 0.2126, 0.0193];
    const GREEN: [f32; 3] = [0.3576, 0.7152, 0.1192];
    const BLUE: [f32; 3] = [0.1805, 0.0722, 0.9505];
    let mut matrix = [0.0; 9];
    for (index, value) in [GREEN, RED, BLUE].concat().into_iter().enumerate() {
        matrix[index] = value;
    }
    space.cal_rgb([0.9505, 1.0, 1.089], None, Some([2.2; 3]), Some(matrix));
}
