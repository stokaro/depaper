//! Tables with many photos: they stay the photos of the file, and need little memory.

use std::io::Cursor;
use std::path::Path;

use depaper_processing::Stop;
use depaper_test_documents::office::{self, Parts, pack};
use depaper_test_documents::old_sheet::{self, Shape};
use image::{ImageFormat, Rgb, RgbImage};

use crate::common::*;
use crate::office::{XLS, XLSX, add, change, convert_file, old_table, shape};

const SHEET: &str = "xl/worksheets/sheet1.xml";
const DRAWING: &str = "xl/drawings/drawing9.xml";

/// With many details, as a real one.
fn photo(wide: u32, high: u32, seed: u32) -> Vec<u8> {
    let photo = RgbImage::from_fn(wide, high, |x, y| {
        let place = (y * wide + x + 1).wrapping_mul(2 * seed + 0x9e37_79b1);
        Rgb([80 + (place >> 25) as u8, (x / 8) as u8, (y / 5) as u8])
    });
    file(&photo, ImageFormat::Jpeg)
}

fn file(picture: &RgbImage, form: ImageFormat) -> Vec<u8> {
    let mut file = Cursor::new(Vec::new());
    picture.write_to(&mut file, form).unwrap();
    file.into_inner()
}

/// Without details, because an invented file in the format of Excel 97 has only 7 MB.
fn smooth_photo(wide: u32, high: u32, seed: u32) -> Vec<u8> {
    let photo = RgbImage::from_fn(wide, high, |x, y| {
        Rgb([
            (seed * 4) as u8,
            (x * 255 / wide) as u8,
            (y * 255 / high) as u8,
        ])
    });
    file(&photo, ImageFormat::Jpeg)
}

/// Red at the left and blue at the right.
fn two_colors(wide: u32, high: u32, form: ImageFormat) -> Vec<u8> {
    let color = |x, _| {
        Rgb(if 2 * x < wide {
            [255, 0, 0]
        } else {
            [0, 0, 255]
        })
    };
    file(&RgbImage::from_fn(wide, high, color), form)
}

/// The numbers and the sizes of the photos in the format JPEG, once for each place.
fn photos(pdf: &Path) -> Vec<[String; 3]> {
    let list = run("pdfimages", &["-list", pdf.to_str().unwrap()]);
    let list = String::from_utf8(list).unwrap();
    let lines = list.lines().skip(2).map(|line| {
        let columns: Vec<_> = line.split_whitespace().collect();
        assert_eq!(columns[8], "jpeg", "{line}");
        [columns[10], columns[3], columns[4]].map(str::to_owned)
    });
    lines.collect()
}

/// A new table with each of these pictures, one below the other. `rows` says how many
/// rows each of them has.
fn new_table(pictures: &[Vec<u8>], rows: usize) -> Parts {
    let places = (0..pictures.len()).map(|number| {
        let row = 9 + number * rows;
        format!(
            "<xdr:oneCellAnchor><xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff>\
             <xdr:row>{row}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from>\
             <xdr:ext cx=\"2400000\" cy=\"{}\"/><xdr:pic><xdr:nvPicPr>\
             <xdr:cNvPr id=\"{}\" name=\"Picture\"/><xdr:cNvPicPr/></xdr:nvPicPr><xdr:blipFill>\
             <a:blip r:embed=\"rId{number}\"/><a:stretch/></xdr:blipFill><xdr:spPr/></xdr:pic>\
             <xdr:clientData/></xdr:oneCellAnchor>",
            (rows - 1) * 190_500,
            number + 2,
        )
    });
    let drawing = format!(
        "<xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/\
         spreadsheetDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
         {}</xdr:wsDr>",
        places.collect::<String>()
    );
    let mut parts = office::xlsx().parts;
    let media_type = "application/vnd.openxmlformats-officedocument.drawing+xml";
    add(
        &mut parts,
        DRAWING,
        drawing.into(),
        [SHEET, "rId99", "drawing", media_type],
    );
    parts.push((
        "xl/drawings/_rels/drawing9.xml.rels".into(),
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
         </Relationships>"
            .into(),
    ));
    for (number, picture) in pictures.iter().enumerate() {
        let name = format!("xl/media/photo{number}.jpg");
        let link = [DRAWING, &format!("rId{number}"), "image", "image/jpeg"];
        add(&mut parts, &name, picture.clone(), link);
    }
    let end = "<drawing r:id=\"rId99\"/></worksheet>";
    change(&mut parts, SHEET, "</worksheet>", end);
    parts
}

/// The same for the format of Excel 97.
fn old_photos(photos: &[Vec<u8>], rows: u16) -> Vec<u8> {
    let pictures = photos.iter().map(|photo| (0x46a, 0xf01d, photo.clone()));
    let shapes = (0..photos.len() as u16).map(|number| Shape {
        settings: vec![(0x4104, u32::from(number) + 1)],
        cells: [1, 1 + number * rows, 4, number * rows + rows],
        ..shape(old_sheet::PICTURE, 75)
    });
    let shapes = old_sheet::shapes(&shapes.collect::<Vec<_>>());
    old_table(&pictures.collect::<Vec<_>>(), &[shapes])
}

/// Distinct JPEGs around 2.5 MB each. The smooth gradients in other tests
/// compress too well to show a second copy of the input.
fn detailed_photo(seed: u32) -> Vec<u8> {
    let mut state = seed + 1;
    let photo = RgbImage::from_fn(1848, 1080, |_, _| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let [red, green, blue, _] = state.to_be_bytes();
        Rgb([red, green, blue])
    });
    file(&photo, ImageFormat::Jpeg)
}

#[test]
fn the_worker_frees_the_photo_file_before_drawing_slides_and_sheets() {
    let dir = folder("large-office-photos");
    let slides = dir.join("talk.pptx");
    let sheet = dir.join("table.xlsx");
    let pictures: Vec<_> = (0..60).map(detailed_photo).collect();
    let size: usize = pictures.iter().map(Vec::len).sum();
    assert!((145_000_000..155_000_000).contains(&size), "{size}");
    std::fs::write(&slides, crate::slides::photo_talk(&pictures)).unwrap();
    std::fs::write(&sheet, pack(&new_table(&pictures, 12))).unwrap();
    drop(pictures);

    // Keep room for the reader, its pictures and the PDF. Keeping the input
    // during drawing or copying it again for the spreadsheet exceeds the limit.
    let mut failures = Vec::new();
    for (file, media, mib) in [(slides, crate::office::PPTX, 744), (sheet, XLSX, 576)] {
        let worker = processing(|_, limits| limits.memory = mib << 20);
        let converted = match worker.office(&file, media, &Stop::default()) {
            Ok(office) => office,
            Err(error) => {
                failures.push(format!("{}: {error}", file.display()));
                continue;
            }
        };
        let bytes = std::fs::metadata(&converted.pdf).unwrap().len();
        assert!(bytes >= size as u64, "{media}: {bytes} and {size}");
        if media == XLSX {
            let mut seen = photos(&converted.pdf);
            seen.sort();
            seen.dedup();
            assert_eq!(seen.len(), 60);
        } else {
            assert_eq!(see(&converted.pdf).pages.len(), 62);
            assert!(converted.text.contains("Longslide59"));
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

/// A list of goods, or a report about damage.
#[test]
fn a_table_with_many_photos_needs_little_memory() {
    let photos: Vec<_> = (0..60).map(|seed| photo(1_241, 931, seed)).collect();
    let smooth: Vec<_> = (0..60).map(|seed| smooth_photo(1_241, 931, seed)).collect();
    let folder = folder("table-photos");
    let new = pack(&new_table(&photos, 12));
    for (name, media_type, content, photos) in [
        ("photos.xlsx", XLSX, new, &photos),
        ("photos.xls", XLS, old_photos(&smooth, 12), &smooth),
    ] {
        let all: usize = photos.iter().map(Vec::len).sum();
        let file = folder.join(name);
        std::fs::write(&file, content).unwrap();
        let processing = processing(|_, limits| limits.memory = 450 << 20);
        let table = processing.office(&file, media_type, &Stop::default());
        let table = table.unwrap_or_else(|error| panic!("{name}: {error}"));
        let mut seen = self::photos(&table.pdf);
        // A photo between two pages is on both of them.
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), 60, "{name}");
        assert!(seen.iter().all(|it| it[1..] == ["1241", "931"]), "{name}");
        let size = std::fs::metadata(&table.pdf).unwrap().len() as usize;
        assert!(size < all + 500_000, "{name}: {size} and {all}");
    }
}

#[test]
fn the_same_photo_is_in_the_file_once() {
    let photo = photo(1_240, 930, 1);
    let content = pack(&new_table(&vec![photo.clone(); 40], 12));
    let table = convert_file(&folder("table-same-photo"), "table.xlsx", XLSX, &content);
    let mut seen = photos(&table.pdf);
    assert!(seen.len() >= 40, "{}", seen.len());
    seen.dedup();
    assert_eq!(seen.len(), 1);
}

/// GridCraft draws such a picture as large as the cell allows, and looks at its form for
/// that.
#[test]
fn a_photo_inside_of_a_cell_keeps_its_place_and_its_form() {
    const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    const RICH: &str = "http://schemas.microsoft.com/office/spreadsheetml/2017/richdata";
    let types = "application/vnd.ms-excel.rdrichvalue";
    let folder = folder("table-cell-photo");
    for (name, wide, high, form) in [
        ("photo", 1_200, 300, ImageFormat::Jpeg),
        ("picture", 300, 700, ImageFormat::Png),
    ] {
        let mut parts = office::xlsx().parts;
        let metadata = format!(
            "<metadata xmlns=\"{MAIN}\" xmlns:xlrd=\"{RICH}\"><metadataTypes count=\"1\">\
             <metadataType name=\"XLRICHVALUE\"/></metadataTypes>\
             <futureMetadata name=\"XLRICHVALUE\" count=\"1\"><bk><extLst>\
             <ext uri=\"{{3e2802c4-a4d2-4d8b-9148-e3be6c30e623}}\"><xlrd:rvb i=\"0\"/></ext>\
             </extLst></bk></futureMetadata><valueMetadata count=\"1\"><bk><rc t=\"1\" v=\"0\"/>\
             </bk></valueMetadata></metadata>"
        );
        let values = format!(
            "<rvData xmlns=\"{RICH}\" count=\"1\"><rv s=\"0\"><v>0</v><v>5</v></rv></rvData>"
        );
        let structures = format!(
            "<rvStructures xmlns=\"{RICH}\" count=\"1\"><s t=\"_localImage\">\
             <k n=\"_rvRel:LocalImageIdentifier\" t=\"i\"/><k n=\"CalcOrigin\" t=\"i\"/></s>\
             </rvStructures>"
        );
        let links = "<richValueRels \
                     xmlns=\"http://schemas.microsoft.com/office/spreadsheetml/2022/richvaluerel\" \
                     xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
                     <rel r:id=\"rId1\"/></richValueRels>";
        let book = "xl/workbook.xml";
        for (part, id, kind, content) in [
            ("xl/metadata.xml", "rId81", "sheetMetadata", metadata),
            (
                "xl/richData/rdrichvalue.xml",
                "rId82",
                "rdRichValue",
                values,
            ),
            (
                "xl/richData/rdrichvaluestructure.xml",
                "rId83",
                "rdRichValueStructure",
                structures,
            ),
            (
                "xl/richData/richValueRel.xml",
                "rId84",
                "richValueRel",
                links.into(),
            ),
        ] {
            let link = [book, id, kind, &format!("{types}+xml")];
            add(&mut parts, part, content.into_bytes(), link);
        }
        parts.push((
            "xl/richData/_rels/richValueRel.xml.rels".into(),
            "<Relationships \
             xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
             </Relationships>"
                .into(),
        ));
        let link = ["xl/richData/richValueRel.xml", "rId1", "image", "image/png"];
        let picture = two_colors(wide, high, form);
        add(&mut parts, "xl/media/cell.png", picture, link);
        let row = "<row r=\"40\" ht=\"150\" customHeight=\"1\"><c r=\"B40\" t=\"e\" vm=\"1\">\
                   <v>#VALUE!</v></c></row></sheetData>";
        change(&mut parts, SHEET, "</sheetData>", row);
        let table = convert_file(&folder, &format!("{name}.xlsx"), XLSX, &pack(&parts));
        assert!(!see(&table.pdf).text.contains("#VALUE!"), "{name}");
        let pages = draw(&table.pdf, 100, false);
        let mut corners = [usize::MAX, usize::MAX, 0, 0];
        for page in &pages {
            let points = page.pixels.as_chunks::<3>().0.iter().enumerate();
            for (at, _) in points.filter(|(_, [red, green, blue])| {
                *green < 60 && (*red > 200 && *blue < 60 || *blue > 200 && *red < 60)
            }) {
                let (x, y) = (at % page.width, at / page.width);
                corners = [
                    corners[0].min(x),
                    corners[1].min(y),
                    corners[2].max(x + 1),
                    corners[3].max(y + 1),
                ];
            }
        }
        let [left, top, right, bottom] = corners.map(|it| it as f64);
        let seen = (right - left) / (bottom - top);
        let wanted = f64::from(wide) / f64::from(high);
        assert!((seen / wanted - 1.0).abs() < 0.08, "{name}: {corners:?}");
        assert!(right - left > 20.0, "{name}: {corners:?}");
    }
}
