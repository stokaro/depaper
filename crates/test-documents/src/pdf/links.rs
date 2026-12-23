//! Links, bookmarks, page labels, and the information about a document.

use std::collections::VecDeque;

use pdf_writer::types::{
    ActionType, AnnotationFlags, AnnotationType, NumberingStyle, OutlineItemFlags,
};
use pdf_writer::writers::{Annotation, Destination, Names, NumberTree, PageLabel};
use pdf_writer::{Content, Date, Finish, Name, Rect, Ref, Str, TextStr};

use super::{File, Parts, Style, area};
use crate::sheet::{Sheet, width_of};

/// What a file says about itself apart from its title.
pub(crate) struct Information {
    pub author: &'static str,
    pub subject: &'static str,
    pub keywords: &'static str,
    pub creator: &'static str,
    pub created: Date,
}

impl File {
    /// Adds a page with five links and the page that three of them lead to. The
    /// links lie over the lines 2 to 6 of the first sheet. The bookmarks have
    /// three levels, and each page has a label of its own.
    pub fn linked_pages(&mut self, sheets: [&Sheet; 2]) {
        let pages = [self.id(), self.id()];
        self.reserved = VecDeque::from(pages);
        let [rules, hours, boats] = [0, 1, 2].map(|line| above(sheets[1], line));
        let named = self.id();
        self.pdf
            .destination(named)
            .page(pages[1])
            .xyz(60.0, hours, None);

        let links = [(); 5].map(|()| self.id());
        let [web, page, name, script, action] = links;
        let mut link = self.link(web, sheets[0], 1);
        link.action()
            .action_type(ActionType::Uri)
            .uri(Str(b"https://example.org/prices"));
        link.finish();
        let mut link = self.link(page, sheets[0], 2);
        link.insert(Name(b"Dest"))
            .start::<Destination>()
            .page(pages[1])
            .xyz(60.0, rules, None);
        link.finish();
        let mut link = self.link(name, sheets[0], 3);
        link.pair(Name(b"Dest"), HOURS);
        link.finish();
        let mut link = self.link(script, sheets[0], 4);
        link.action()
            .action_type(ActionType::JavaScript)
            .js_string(TextStr("app.alert('Hello');"));
        link.finish();
        let mut link = self.link(action, sheets[0], 5);
        link.action()
            .action_type(ActionType::GoTo)
            .destination()
            .page(pages[1])
            .xyz(60.0, boats, None);
        link.finish();

        for (sheet, annotations) in sheets.into_iter().zip([links.to_vec(), Vec::new()]) {
            let mut content = Content::new();
            self.draw(&mut content, sheet, Style::Embedded);
            let parts = Parts {
                annotations,
                ..Parts::default()
            };
            self.page(area(sheet), content, parts);
        }
        self.write_bookmarks(pages, [rules, hours, boats]);
        self.write_labels();
        let names = self.id();
        self.pdf
            .indirect(names)
            .start::<Names>()
            .destinations()
            .names()
            .insert(HOURS, named);
        self.entries.push((b"Names", names));
    }

    /// Starts a link over a line of the sheet.
    fn link(&mut self, id: Ref, sheet: &Sheet, line: usize) -> Annotation<'_> {
        let run = &sheet.runs[line];
        let width = width_of(&run.text, run.typeface, run.size);
        let bottom = sheet.height - run.baseline - 0.3 * run.size;
        let mut link = self.pdf.annotation(id);
        link.subtype(AnnotationType::Link)
            .flags(AnnotationFlags::PRINT)
            .border(0.0, 0.0, 0.0, None)
            .rect(Rect::new(
                run.left,
                bottom,
                run.left + width,
                above(sheet, line),
            ));
        link
    }

    /// ```text
    /// Handbook
    ///     Rules (bold, red and closed)
    ///         Opening hours
    ///         Łodzie (boats)
    /// Price list (a web page)
    /// ```
    fn write_bookmarks(&mut self, pages: [Ref; 2], [rules, hours, boats]: [f32; 3]) {
        let ids = [(); 6].map(|()| self.id());
        let [outline, book, rules_id, hours_id, boats_id, prices] = ids;
        self.pdf.outline(outline).first(book).last(prices).count(3);
        self.entries.push((b"Outlines", outline));

        let mut item = self.pdf.outline_item(book);
        item.title(TextStr("Handbook")).parent(outline).next(prices);
        item.first(rules_id).last(rules_id).count(1);
        item.dest().page(pages[0]).fit();
        item.finish();
        let mut item = self.pdf.outline_item(rules_id);
        item.title(TextStr("Rules")).parent(book);
        // A negative number of children says that they are not shown.
        item.first(hours_id).last(boats_id).count(-2);
        item.color_rgb(0.8, 0.1, 0.1).flags(OutlineItemFlags::BOLD);
        item.dest().page(pages[1]).xyz(60.0, rules, None);
        item.finish();
        let mut item = self.pdf.outline_item(hours_id);
        item.title(TextStr("Opening hours"));
        item.parent(rules_id).next(boats_id);
        item.dest().page(pages[1]).xyz(60.0, hours, None);
        item.finish();
        let mut item = self.pdf.outline_item(boats_id);
        item.title(TextStr("Łodzie"))
            .parent(rules_id)
            .prev(hours_id);
        item.dest().page(pages[1]).xyz(60.0, boats, None);
        item.finish();
        let mut item = self.pdf.outline_item(prices);
        item.title(TextStr("Price list")).parent(outline).prev(book);
        item.insert(Name(b"A"))
            .start::<pdf_writer::writers::Action>()
            .action_type(ActionType::Uri)
            .uri(Str(b"https://example.org/prices"));
        item.finish();
    }

    /// The first page has the label "i", the second one "R-5".
    fn write_labels(&mut self) {
        let [labels, first, second] = [(); 3].map(|()| self.id());
        self.pdf
            .indirect(first)
            .start::<PageLabel>()
            .style(NumberingStyle::LowerRoman);
        self.pdf
            .indirect(second)
            .start::<PageLabel>()
            .prefix(TextStr("R-"))
            .style(NumberingStyle::Arabic)
            .offset(5);
        self.pdf
            .indirect(labels)
            .start::<NumberTree<Ref>>()
            .nums()
            .insert(0, first)
            .insert(1, second);
        self.entries.push((b"PageLabels", labels));
    }
}

/// The name of a place on the second page.
const HOURS: Str = Str(b"opening-hours");

/// The height above a line, measured from the bottom of the page.
fn above(sheet: &Sheet, line: usize) -> f32 {
    let run = &sheet.runs[line];
    sheet.height - run.baseline + run.size
}
