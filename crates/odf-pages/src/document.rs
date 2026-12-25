//! Inserted letters and tables of OpenDocument. LibreOffice keeps a picture of
//! them in the file, mostly in a format that only LibreOffice reads.

use std::collections::HashSet;

use craft_xml::{El, Node};
use deckcraft_model::style::Fill;
use deckcraft_model::text::{Anchor, AutoFit, BodyProps};
use deckcraft_model::{Geom, Line, Shape, ShapeKind, TextBody};

use crate::shape::{Canvas, Place, Setup, xfrm};
use crate::styles::{Layers, Styles};
use crate::table::{flat, repeated};
use crate::text::{Base, Fields};
use crate::xml::read;

/// What fits into a frame on a page. The text has the words of all cells.
const MOST_ROWS: usize = 200;
const MOST_COLUMNS: usize = 100;

const COLUMNS: &str = "table:number-columns-repeated";

impl Canvas<'_, '_, '_> {
    /// Draws a letter or the first sheet of a table into the frame. False if the
    /// object is something else.
    pub fn document(&mut self, object: &El, place: &Place) -> bool {
        if place.rect.area() <= 0.0 {
            return false;
        }
        let Some(content) = self.inside(object, "content.xml") else {
            return false;
        };
        let content = read(&content);
        self.store().lost.is_cut |= !content.is_whole;
        let common = self
            .inside(object, "styles.xml")
            .and_then(|part| read(&part).root);
        let Some(root) = content.root else {
            return false;
        };
        let body = root.child("office:body");
        let sheets = body.and_then(|body| body.child("office:spreadsheet"));
        let sheets = sheets
            .into_iter()
            .flat_map(|sheets| sheets.children("table:table"));
        let mut sheets = sheets.filter_map(|sheet| Some((sheet, used(sheet)?)));
        let first = sheets.next();
        let others: Vec<_> = sheets.flat_map(|(sheet, _)| words(sheet)).collect();

        let styles = Styles::new(common.as_ref(), Some(&root));
        let setup = Setup {
            pages: Vec::new(),
            hidden_layers: HashSet::new(),
            has_tenths: self.has_tenths(),
        };
        let fields = Fields::default();
        let is_dark = self.is_on_dark(None);
        let id = self.store().id();
        let mut inner = Canvas::new(&styles, &fields, self.store(), &setup, None, None, None);
        let base = |family: &str| {
            let mut layers = Layers::default();
            layers.extend(styles.default_style(family));
            Base {
                layers,
                levels: Vec::new(),
                is_dark,
            }
        };
        let mut rect = place.rect;
        let kind = if let Some(text) = body.and_then(|body| body.child("office:text")) {
            let paragraphs = inner.read(&base("paragraph"), text);
            Kind::Letter(TextBody {
                body: BodyProps {
                    inset_l: Some(0.0),
                    inset_t: Some(0.0),
                    inset_r: Some(0.0),
                    inset_b: Some(0.0),
                    anchor: Some(Anchor::Top),
                    wrap: Some(true),
                    autofit: Some(AutoFit::Shrink {
                        font_scale: Some(1.0),
                        line_reduction: 0.0,
                    }),
                    ..BodyProps::default()
                },
                paragraphs,
                ..TextBody::default()
            })
        } else if let Some((sheet, used)) = &first {
            let (width, height) = (place.rect.width(), place.rect.height());
            let mut table = inner.table(used, &base("table-cell"), (width, height));
            let own_width = table.cols.iter().sum::<f64>().max(1.0);
            let own_height = table.rows.iter().map(|row| row.height).sum::<f64>();
            // The cells keep their form, so one side of the frame can stay empty.
            let scale = (width / own_width).min(height / own_height.max(1.0));
            rect = rect.with_size((own_width * scale, own_height * scale));
            for column in &mut table.cols {
                *column *= scale;
            }
            for row in &mut table.rows {
                row.height *= scale;
                let runs = row
                    .cells
                    .iter_mut()
                    .flat_map(|cell| &mut cell.text.paragraphs);
                for run in runs.flat_map(|paragraph| &mut paragraph.runs) {
                    let size = run.props.size.unwrap_or(18.0) * scale.min(1.0);
                    run.props.size = Some(size.max(1.0));
                }
            }
            let all = words(sheet);
            let is_cut = all.len() > words(used).len();
            Kind::Table(table, if is_cut { all } else { Vec::new() })
        } else {
            return false;
        };
        let (_, comments) = inner.done();
        self.keep(comments);
        let shape = Shape {
            id,
            xfrm: Some(xfrm(rect, place.turn)),
            ..Shape::default()
        };
        match kind {
            Kind::Letter(text) => self.push(Shape {
                geom: Geom::preset("rect"),
                fill: Some(Fill::None),
                line: Some(Line::none()),
                text: Some(text),
                text_box: true,
                ..shape
            }),
            Kind::Table(table, more) => {
                self.push(Shape {
                    kind: ShapeKind::Table(table),
                    ..shape
                });
                self.only_text(more);
            }
        }
        self.only_text(others);
        true
    }
}

enum Kind {
    Letter(TextBody),
    /// And the words, if the table is too large for the frame.
    Table(deckcraft_model::Table, Vec<String>),
}

fn words(sheet: &El) -> Vec<String> {
    let lines = sheet.descendants().filter(|it| it.name == "text:p");
    lines
        .map(El::deep_text)
        .filter(|line| !line.trim().is_empty())
        .collect()
}

fn cells(row: &El) -> impl Iterator<Item = &El> {
    let names = ["table:table-cell", "table:covered-table-cell"];
    row.elements()
        .filter(move |cell| names.contains(&cell.name.as_str()))
}

/// The part of a sheet between its first and its last cell with a text. A sheet
/// has a million rows, and nearly all of them are empty.
fn used(sheet: &El) -> Option<El> {
    let has_text = |cell: &El| cell.child("text:p").is_some();
    let mut rows = Vec::new();
    flat(sheet, &["table:table-row"], &mut rows);
    let (mut left, mut right) = (usize::MAX, 0);
    for row in &rows {
        let mut at = 0_usize;
        for cell in cells(row) {
            let end = at.saturating_add(repeated(cell, COLUMNS));
            if has_text(cell) {
                (left, right) = (left.min(at), right.max(end));
            }
            at = end;
        }
    }
    let right = right.min(left.saturating_add(MOST_COLUMNS));
    let is_used = |row: &&El| cells(row).any(has_text);
    let first = rows.iter().position(is_used)?;
    let last = rows.iter().rposition(is_used)?;
    let mut columns = Vec::new();
    flat(sheet, &["table:table-column"], &mut columns);
    let mut children = between(columns.into_iter(), left, right);
    let rows = rows[first..=last].iter().take(MOST_ROWS);
    children.extend(rows.map(|row| {
        Node::El(El {
            name: row.name.clone(),
            attrs: row.attrs.clone(),
            children: between(cells(row), left, right),
        })
    }));
    Some(El {
        name: sheet.name.clone(),
        attrs: Vec::new(),
        children,
    })
}

/// The columns or the cells from one place to another.
fn between<'a>(all: impl Iterator<Item = &'a El>, left: usize, right: usize) -> Vec<Node> {
    let mut at = 0_usize;
    let mut found = Vec::new();
    for element in all {
        let end = at.saturating_add(repeated(element, COLUMNS));
        let count = end.min(right).saturating_sub(at.max(left));
        if count > 0 {
            let mut element = element.clone();
            element.attrs.retain(|(name, _)| name != COLUMNS);
            element.attrs.push((COLUMNS.into(), count.to_string()));
            found.push(Node::El(element));
        }
        at = end;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::parse;

    #[test]
    fn only_the_used_part_of_a_sheet_counts() {
        let sheet = r#"<table:table>
            <table:table-column table:style-name="a" table:number-columns-repeated="3"/>
            <table:table-column table:style-name="b" table:number-columns-repeated="16381"/>
            <table:table-row table:number-rows-repeated="79"><table:table-cell table:number-columns-repeated="16384"/></table:table-row>
            <table:table-row><table:table-cell table:number-columns-repeated="2"/><table:table-cell><text:p>One</text:p></table:table-cell><table:table-cell table:number-columns-repeated="16381"/></table:table-row>
            <table:table-row><table:table-cell table:number-columns-repeated="3"/><table:table-cell table:number-columns-repeated="2"><text:p>Two</text:p></table:table-cell></table:table-row>
            <table:table-row table:number-rows-repeated="1048495"><table:table-cell table:number-columns-repeated="16384"/></table:table-row>
        </table:table>"#;
        let sheet = parse(sheet.as_bytes()).unwrap();
        let used = used(&sheet).unwrap();
        let count = |it: &El| {
            (
                it.attr("table:style-name").map(str::to_owned),
                repeated(it, COLUMNS),
            )
        };
        let columns: Vec<_> = used.children("table:table-column").map(count).collect();
        assert_eq!(columns, [(Some("a".into()), 1), (Some("b".into()), 2)]);
        let rows: Vec<Vec<_>> = used
            .children("table:table-row")
            .map(|row| {
                cells(row)
                    .map(|cell| (cell.deep_text(), repeated(cell, COLUMNS)))
                    .collect()
            })
            .collect();
        assert_eq!(
            rows,
            [
                vec![("One".into(), 1), (String::new(), 2)],
                vec![(String::new(), 1), ("Two".into(), 2)],
            ]
        );
        assert_eq!(super::used(&parse(b"<table:table/>").unwrap()), None);
    }
}
