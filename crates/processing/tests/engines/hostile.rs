//! Files that somebody made to hurt the server. Each one ends its own call and
//! nothing else: with a valid archive file, or with an error that says why.

use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use base64::prelude::{BASE64_STANDARD, Engine};
use depaper_processing::{
    Error, FileError, InstallationError, Output, Preview, Settings, Source, Stop,
};
use flate2::Compression;
use flate2::write::ZlibEncoder;

use crate::archive::pdf_of;
use crate::common::*;

type Objects = Vec<Vec<u8>>;

pub fn stream(entries: &str, content: &[u8]) -> Vec<u8> {
    let head = format!("<<{entries}/Length {}>>stream\n", content.len());
    [head.as_bytes(), content, b"\nendstream"].concat()
}

/// So many megabytes that become a small file.
pub fn zeros(megabytes: usize) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
    let block = vec![b' '; 1 << 20];
    for _ in 0..megabytes {
        encoder.write_all(&block).unwrap();
    }
    encoder.finish().unwrap()
}

fn compressed(content: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(content).unwrap();
    encoder.finish().unwrap()
}

/// A page with these entries and this content. Own objects start at number 5.
fn page(entries: &str, content: &[u8], others: &[Vec<u8>]) -> Objects {
    let mut objects: Objects = vec![
        b"<</Type/Catalog/Pages 2 0 R/Outlines 5 0 R>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 200 200]>>".to_vec(),
        format!("<</Type/Page/Parent 2 0 R/Contents 4 0 R{entries}>>").into_bytes(),
        stream("", content),
    ];
    objects.extend_from_slice(others);
    objects
}

fn text(text: &str) -> Vec<u8> {
    text.as_bytes().to_vec()
}

/// Names and objects of PDFs, each with one trap.
fn traps() -> Vec<(&'static str, Vec<u8>)> {
    let deep = |open: &str, close: &str, depth: usize| open.repeat(depth) + &close.repeat(depth);
    let form = |entries: &str, content: &str| {
        stream(
            &format!("/Type/XObject/Subtype/Form/BBox[0 0 200 200]{entries}"),
            content.as_bytes(),
        )
    };
    let image = |entries: &str, content: &[u8]| {
        stream(&format!("/Type/XObject/Subtype/Image{entries}"), content)
    };
    let shown = "/Resources<</XObject<</X 5 0 R>>>>";
    let drawn = b"q 100 0 0 100 0 0 cm /X Do Q";
    let mut traps: Vec<(&str, Objects)> = Vec::new();

    // Deep nesting, in the file and in a content.
    traps.push((
        "nested-arrays",
        page("", b"", &[text(&deep("[", "]", 200_000))]),
    ));
    traps.push((
        "nested-dictionaries",
        page(
            &format!("/X{}1{}", "<</X".repeat(100_000), ">>".repeat(100_000)),
            b"",
            &[],
        ),
    ));
    traps.push((
        "nested-content",
        page("", deep("[", "]", 300_000).as_bytes(), &[]),
    ));
    traps.push((
        "nested-states",
        page("", "q ".repeat(1_000_000).as_bytes(), &[]),
    ));
    traps.push(("too-many-ends", page("", b"Q Q Q Q 0 0 10 10 re f", &[])));
    traps.push((
        "nested-marks",
        page("", "/P BMC ".repeat(300_000).as_bytes(), &[]),
    ));

    // Loops.
    let mut own_child = page("", b"", &[]);
    own_child[1] = text("<</Type/Pages/Kids[2 0 R 3 0 R]/Count 2/MediaBox[0 0 200 200]>>");
    traps.push(("page-tree-loop", own_child));
    let mut own_parent = page("", b"", &[]);
    own_parent[1] = text("<</Type/Pages/Kids[3 0 R]/Count 1/Parent 2 0 R>>");
    traps.push(("parent-loop", own_parent));
    traps.push((
        "form-loop",
        page(
            shown,
            b"/X Do",
            &[form("/Resources<</XObject<</X 5 0 R>>>>", "/X Do")],
        ),
    ));
    let mut chain: Objects = Vec::new();
    for number in 6..3000 {
        // Each drawing shows the next one twice.
        chain.push(form(
            &format!("/Resources<</XObject<</X {number} 0 R>>>>"),
            "/X Do /X Do",
        ));
    }
    chain.push(form("", "0 0 10 10 re f"));
    traps.push(("form-chain", page(shown, b"/X Do", &chain)));
    traps.push((
        "letter-loop",
        page(
            "/Resources<</Font<</F 5 0 R>>>>",
            b"BT /F 12 Tf 10 10 Td (aaaa) Tj ET",
            &[
                text(
                    "<</Type/Font/Subtype/Type3/FontBBox[0 0 1000 1000]/FontMatrix[.001 0 0 .001 0 0]\
                     /FirstChar 97/LastChar 97/Widths[1000]/Encoding<</Differences[97/a]>>\
                     /CharProcs<</a 6 0 R>>/Resources<</Font<</F 5 0 R>>>>>>",
                ),
                stream("", b"1000 0 d0 BT /F 1000 Tf (a) Tj ET"),
            ],
        ),
    ));
    traps.push((
        "bookmark-loop",
        page(
            "",
            b"",
            &[
                text("<</Type/Outlines/First 6 0 R/Last 6 0 R/Count 1>>"),
                text(
                    "<</Title(a)/Parent 5 0 R/Next 6 0 R/First 6 0 R/Last 6 0 R/Dest[3 0 R/Fit]>>",
                ),
            ],
        ),
    ));
    let mut names = page("/Annots[<</Subtype/Link/Rect[0 0 9 9]/Dest(a)>>]", b"", &[]);
    names[0] = text("<</Type/Catalog/Pages 2 0 R/Names<</Dests 5 0 R>>>>");
    names.push(text("<</Kids[5 0 R 5 0 R]/Limits[(a)(z)]>>"));
    traps.push(("name-tree-loop", names));
    traps.push((
        "mask-loop",
        page(
            shown,
            drawn,
            &[image(
                "/Width 2/Height 2/BitsPerComponent 8/ColorSpace/DeviceGray/SMask 5 0 R",
                b"1234",
            )],
        ),
    ));
    traps.push((
        "color-loop",
        page(
            "/Resources<</ColorSpace<</C 5 0 R>>>>",
            b"/C cs 1 sc 0 0 10 10 re f",
            &[text("[/Indexed 5 0 R 1 <0011>]")],
        ),
    ));
    traps.push(("content-loop", {
        let mut objects = page("", b"", &[]);
        objects[3] = text("[4 0 R 4 0 R]");
        objects
    }));
    traps.push(("reference-loop", {
        let mut objects = page("/Rotate 5 0 R/Resources 6 0 R", b"", &[]);
        objects.push(text("6 0 R"));
        objects.push(text("5 0 R"));
        objects
    }));

    // Much data from a small file.
    let bomb = zeros(3000);
    let mut objects = page("", b"", &[]);
    objects[3] = stream("/Filter/FlateDecode", &bomb);
    traps.push(("content-bomb", objects));
    let mut objects = page("", b"", &[]);
    objects[3] = stream(
        "/Filter[/FlateDecode/FlateDecode/FlateDecode]",
        &compressed(&compressed(&bomb)),
    );
    traps.push(("content-bomb-in-a-bomb", objects));
    let size =
        "/Width 50000/Height 50000/BitsPerComponent 8/ColorSpace/DeviceRGB/Filter/FlateDecode";
    traps.push(("picture-bomb", page(shown, drawn, &[image(size, &bomb)])));
    traps.push((
        "profile-bomb",
        page(
            "/Resources<</ColorSpace<</C[/ICCBased 5 0 R]>>>>",
            b"/C cs 1 0 0 sc 0 0 10 10 re f",
            &[stream("/N 3/Filter/FlateDecode", &bomb)],
        ),
    ));
    let font = "<</Type/Font/Subtype/TrueType/BaseFont/A/FirstChar 97/LastChar 97/Widths[500]\
                /Encoding/WinAnsiEncoding/FontDescriptor 6 0 R/ToUnicode 7 0 R>>";
    let descriptor = "<</Type/FontDescriptor/FontName/A/Flags 32/FontBBox[0 0 1 1]/ItalicAngle 0\
                      /Ascent 1/Descent 0/CapHeight 1/StemV 1/FontFile2 7 0 R>>";
    traps.push((
        "font-bomb",
        page(
            "/Resources<</Font<</F 5 0 R>>>>",
            b"BT /F 12 Tf (a) Tj ET",
            &[
                text(font),
                text(descriptor),
                stream("/Length1 9/Filter/FlateDecode", &bomb),
            ],
        ),
    ));

    // Numbers that no page has.
    for (name, area) in [
        ("huge-page", "[0 0 1e38 1e38]"),
        ("empty-page", "[0 0 0 0]"),
        ("page-without-numbers", "[(a) /b null true]"),
        (
            "endless-page",
            "[0 0 99999999999999999999999999999999999999999999999999 1]",
        ),
        ("tiny-page", "[0 0 0.00001 0.00001]"),
        ("far-page", "[2000000000 2000000000 2000000200 2000000200]"),
        ("reversed-page", "[200 200 0 0]"),
    ] {
        let entry = format!("/MediaBox{area}");
        traps.push((name, page(&entry, b"0 0 10 10 re f", &[])));
    }
    traps.push(("huge-unit", page("/UserUnit 1e30", b"0 0 10 10 re f", &[])));
    traps.push((
        "negative-unit",
        page("/UserUnit -1", b"0 0 10 10 re f", &[]),
    ));
    traps.push(("odd-turn", page("/Rotate 45", b"0 0 10 10 re f", &[])));
    traps.push((
        "huge-turn",
        page("/Rotate 9223372036854775807", b"0 0 10 10 re f", &[]),
    ));
    traps.push((
        "huge-matrix",
        page(
            shown,
            b"1e38 0 0 1e38 1e38 1e38 cm /X Do",
            &[form("", "0 0 1 1 re f")],
        ),
    ));
    for (name, entries) in [
        (
            "huge-picture",
            "/Width 2147483647/Height 2147483647/BitsPerComponent 16/ColorSpace/DeviceCMYK",
        ),
        (
            "negative-picture",
            "/Width -5/Height -5/BitsPerComponent 8/ColorSpace/DeviceRGB",
        ),
        (
            "odd-bits",
            "/Width 5/Height 5/BitsPerComponent 7/ColorSpace/DeviceRGB",
        ),
        (
            "huge-columns",
            "/Width 5/Height 5/BitsPerComponent 8/ColorSpace/DeviceRGB/Filter/FlateDecode/DecodeParms<</Predictor 15/Columns 2147483647/Colors 2147483647>>",
        ),
        (
            "huge-fax",
            "/Width 65000/Height 65000/BitsPerComponent 1/ColorSpace/DeviceGray/Filter/CCITTFaxDecode/DecodeParms<</K -1/Columns 65000/Rows 65000>>",
        ),
    ] {
        traps.push((name, page(shown, drawn, &[image(entries, b"x")])));
    }
    let cid = "<</Type/Font/Subtype/Type0/BaseFont/A/Encoding/Identity-H/DescendantFonts[6 0 R]>>";
    let child = "<</Type/Font/Subtype/CIDFontType2/BaseFont/A/CIDSystemInfo<</Registry(Adobe)\
                 /Ordering(Identity)/Supplement 0>>/FontDescriptor 7 0 R\
                 /W[0 4294967295 500 -5 9223372036854775807 500]>>";
    traps.push((
        "huge-widths",
        page(
            "/Resources<</Font<</F 5 0 R>>>>",
            b"BT /F 12 Tf <00010002> Tj ET",
            &[
                text(cid),
                text(child),
                text(&descriptor.replace("7 0 R", "8 0 R")),
                stream("", b"no font"),
            ],
        ),
    ));
    let mut many = page("", b"0 0 10 10 re f", &[]);
    many[1] = [
        b"<</Type/Pages/MediaBox[0 0 9 9]/Count 100000/Kids[".to_vec(),
        b"3 0 R ".repeat(100_000),
        b"]>>".to_vec(),
    ]
    .concat();
    traps.push(("the-same-page-many-times", many));
    let mut count = page("", b"0 0 10 10 re f", &[]);
    count[1] = text("<</Type/Pages/Kids[3 0 R]/Count 2000000000/MediaBox[0 0 200 200]>>");
    traps.push(("wrong-count", count));

    let mut files: Vec<_> = traps
        .into_iter()
        .map(|(name, objects)| (name, pdf_of(&objects)))
        .collect();

    // Files with a wrong structure.
    let good = pdf_of(&page("", b"0 0 10 10 re f", &[]));
    let changed = |from: &str, to: &str| {
        let file = String::from_utf8_lossy(&good).into_owned();
        assert!(file.contains(from), "{from}");
        file.replace(from, to).into_bytes()
    };
    for (name, length) in [
        ("negative-length", "-1"),
        ("huge-length", "99999999999999"),
        ("zero-length", "0"),
        ("length-of-itself", "4 0 R"),
    ] {
        files.push((name, changed("/Length 14", &format!("/Length {length}"))));
    }
    files.push(("table-loop", changed("/Root", "/Prev 9/XRefStm 9/Root")));
    files.push(("huge-table", changed("/Size 5", "/Size 2147483647")));
    files.push(("no-root", changed("/Root 1 0 R", "/Root 9 0 R")));
    files.push(("root-is-a-page", changed("/Root 1 0 R", "/Root 3 0 R")));
    files.push(("only-the-first-line", b"%PDF-1.7\n".to_vec()));
    files.push(("no-end", good[..good.len() / 2].to_vec()));
    files
}

/// What a call may answer about such a file.
pub fn is_expected(error: &Error) -> bool {
    match error {
        // A mistake of Depaper is never the right answer.
        Error::File(FileError::Defect) | Error::Settings(_) | Error::Canceled => false,
        Error::File(_) => true,
        // The limits for memory, time and files are there for this case.
        Error::Installation(error) => {
            use InstallationError::*;
            match error {
                Stopped { .. } | Killed { .. } | OutOfMemory { .. } => true,
                // A process that hangs is a mistake too. Little processor time
                // does not show it, because the machine can be busy.
                TookTooLong { was_idle, .. } => !was_idle,
                _ => false,
            }
        }
    }
}

fn check(folder: &str, files: Vec<(&'static str, Vec<u8>)>, source: Source) {
    let folder = crate::common::folder(folder);
    let place = folder.join("temporary");
    std::fs::create_dir(&place).unwrap();
    let processing = processing(|_, limits| {
        limits.folder.clone_from(&place);
        limits.time = Duration::from_secs(20);
        limits.short_time = Duration::from_secs(20);
        limits.short_at_once = 4;
    });
    let mut archives: Vec<PathBuf> = Vec::new();
    let mut wrong = Vec::new();
    let next = std::sync::Mutex::new(files.into_iter());
    let results = std::sync::Mutex::new((&mut archives, &mut wrong));
    let work = || {
        loop {
            let Some((name, content)) = next.lock().unwrap().next() else {
                break;
            };
            let file = folder.join(name);
            std::fs::write(&file, &content).unwrap();
            let start = Instant::now();
            let stop = Stop::default();
            let settings = settings(always);
            let processed = processing.process(&file, source, &settings, &stop);
            let preview = Preview {
                page: 0,
                width: 200,
                height: 200,
                pixels: Settings::default()
                    .max_image_pixels
                    .map(|pixels| pixels as u64),
            };
            let picture = processing.picture(&file, source, preview, &stop);
            let seconds = start.elapsed().as_secs_f32();
            println!(
                "{name} ({seconds:.1} s): {}; {}",
                processed
                    .as_ref()
                    .map_or_else(Error::to_string, |processed| processed.report.to_string()),
                picture
                    .as_ref()
                    .map_or_else(Error::to_string, |picture| picture.width.to_string()),
            );
            let mut results = results.lock().unwrap();
            for error in [processed.as_ref().err(), picture.as_ref().err()]
                .into_iter()
                .flatten()
            {
                if !is_expected(error) {
                    results.1.push(format!("{name}: {error}"));
                }
            }
            if let Some(archive) = processed.ok().and_then(|processed| processed.archive) {
                let kept = folder.join(format!("{name}-archive.pdf"));
                std::fs::copy(&archive, &kept).unwrap();
                results.0.push(kept);
            }
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(4)
        {
            scope.spawn(work);
        }
    });
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert_valid(Output::PdfA2, &archives);
    assert_eq!(std::fs::read_dir(place).unwrap().count(), 0);
}

/// PDFium has no memory left in the middle of its work.
#[test]
fn a_drawing_with_too_many_lines_ends_at_once() {
    let folder = folder("many-lines");
    let file = folder.join("lines.pdf");
    let text = b"BT /F 10 Tf 5 90 Td (A text that is long enough to count as the text of this page) Tj ET\n";
    let content = [&text[..], &b"0 0 m 10 10 l S\n".repeat(8_000_000)].concat();
    let entries = "/Resources<</Font<</F<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>>>>>";
    let mut objects = page(entries, b"", &[]);
    objects[3] = stream("/Filter/FlateDecode", &compressed(&content));
    std::fs::write(&file, pdf_of(&objects)).unwrap();
    let start = Instant::now();
    let (stop, settings) = (Stop::default(), settings(|_| {}));
    let preview = Preview {
        page: 0,
        width: 200,
        height: 200,
        pixels: None,
    };
    let errors = [
        PROCESSING.facts(&file, &stop).err(),
        PROCESSING.picture(&file, Source::Pdf, preview, &stop).err(),
        PROCESSING
            .process(&file, Source::Pdf, &settings, &stop)
            .err(),
    ];
    for error in errors.into_iter().flatten() {
        // PDFium for musl ends the process itself then, without a message. So
        // the error can only name the limit as an example.
        let is_clear = match &error {
            Error::Installation(InstallationError::OutOfMemory { .. }) => true,
            Error::Installation(InstallationError::Stopped { .. }) => cfg!(target_env = "musl"),
            _ => false,
        };
        assert!(is_clear, "{error}");
    }
    let needed = start.elapsed();
    assert!(needed < Duration::from_secs(120), "{needed:?}");
}

/// Other viewers show the page without the drawings that have no end.
#[test]
fn drawings_without_an_end_are_left_out() {
    let folder = folder("endless-drawings");
    let drawing = |resources: &str, content: &str| {
        let entries =
            format!("/Type/XObject/Subtype/Form/BBox[0 0 200 200]/Filter/FlateDecode{resources}");
        stream(&entries, &compressed(content.as_bytes()))
    };
    let next = |number: usize| format!("/Resources<</XObject<</X {number} 0 R>>>>");
    let itself = vec![drawing(&next(5), "0 0 1 rg 10 10 20 20 re f /X Do /X Do")];
    // Ten times ten times ten, and so on: a billion drawings.
    let mut tree: Vec<_> = (6..15)
        .map(|number| drawing(&next(number), &"/X Do ".repeat(10)))
        .collect();
    tree.push(drawing("", "0 0 1 rg 10 10 20 20 re f"));
    for (name, others) in [("itself", itself), ("tree", tree)] {
        let sentence = "This sentence stands beside a drawing that never comes to its end";
        let content = format!("BT /F 5 Tf 5 90 Td ({sentence}) Tj ET /X Do");
        let resources = "/Resources<</XObject<</X 5 0 R>>\
                         /Font<</F<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>>>>>";
        let file = folder.join(name);
        std::fs::write(&file, pdf_of(&page(resources, content.as_bytes(), &others))).unwrap();
        let (stop, settings) = (Stop::default(), settings(always));
        let processed = PROCESSING.process(&file, Source::Pdf, &settings, &stop);
        let processed = processed.unwrap();
        assert_eq!(processed.text, sentence, "{name}");
        let report = processed.report.to_string();
        assert!(report.contains("contain themselves"), "{name}: {report}");
        assert_archive(&processed, Output::PdfA2);
        let preview = Preview {
            page: 0,
            width: 200,
            height: 200,
            pixels: None,
        };
        let picture = PROCESSING.picture(&file, Source::Pdf, preview, &stop);
        let picture = image::load_from_memory(&picture.unwrap().webp).unwrap();
        // The drawing itself is there.
        assert_eq!(
            picture.to_rgb8().get_pixel(20, 180).0,
            [0, 0, 255],
            "{name}"
        );
    }
}

#[test]
fn a_hostile_pdf_ends_only_its_own_call() {
    check("hostile-pdf", traps(), Source::Pdf);
}

fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let body = [kind.as_slice(), data].concat();
    let mut sum = flate2::Crc::new();
    sum.update(&body);
    let length = u32::try_from(data.len()).unwrap().to_be_bytes();
    [&length, body.as_slice(), &sum.sum().to_be_bytes()].concat()
}

fn png(width: u32, height: u32, data: &[u8]) -> Vec<u8> {
    let head = [
        &width.to_be_bytes()[..],
        &height.to_be_bytes(),
        &[8, 2, 0, 0, 0],
    ]
    .concat();
    let parts = [
        chunk(b"IHDR", &head),
        chunk(b"IDAT", data),
        chunk(b"IEND", b""),
    ];
    [b"\x89PNG\r\n\x1a\n".to_vec(), parts.concat()].concat()
}

#[test]
fn a_hostile_picture_ends_only_its_own_call() {
    let content = |name| sample(name).facts.content.clone();
    let half = |name| {
        let content = content(name);
        content[..content.len() / 2].to_vec()
    };
    let mut loop_of_pages = content("pages.tif");
    // The first list of entries says where the second one is. Now it is its own
    // next one.
    let start = u32::from_le_bytes(loop_of_pages[4..8].try_into().unwrap()) as usize;
    let count = u16::from_le_bytes(loop_of_pages[start..start + 2].try_into().unwrap()) as usize;
    let next = start + 2 + count * 12;
    loop_of_pages[next..next + 4].copy_from_slice(&u32::try_from(start).unwrap().to_le_bytes());
    let mut long_profile = content("photo-profile.jpg");
    let at = long_profile
        .windows(11)
        .position(|part| part == b"ICC_PROFILE")
        .unwrap();
    long_profile[at + 14..at + 18].copy_from_slice(&u32::MAX.to_be_bytes());
    check(
        "hostile-pictures",
        vec![
            ("huge.png", png(u32::MAX >> 1, u32::MAX >> 1, b"")),
            ("bomb.png", png(40_000, 40_000, &zeros(4000))),
            ("wide.png", png(150_000_000, 1, &zeros(430))),
            ("no-pixels.png", png(0, 0, b"")),
            ("no-data.png", png(100, 100, b"")),
            ("half.jpg", half("photo-turned.jpg")),
            ("half.tif", half("pages.tif")),
            ("half.gif", half("page.gif")),
            ("half.webp", half("page.webp")),
            ("half.bmp", half("page.bmp")),
            ("half.heic", half("page.heic")),
            ("loop.tif", loop_of_pages),
            ("long-profile.jpg", long_profile),
            ("only-a-start.jpg", b"\xff\xd8\xff\xe0".to_vec()),
        ],
        Source::Picture,
    );
}

/// A small generator with a fixed start, so that a failure can be repeated.
pub struct Random(pub u64);

impl Random {
    pub fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit.max(1) as u64) as usize
    }
}

/// Changes a few places of real documents. `DEPAPER_FUZZ_FILES` sets the
/// number of files, and `DEPAPER_FUZZ_START` starts with other ones.
#[test]
fn changed_documents_end_only_their_own_call() {
    let number = |name, default| {
        let value = std::env::var(name).ok();
        value.map_or(default, |value| value.parse().expect(name))
    };
    let count = number("DEPAPER_FUZZ_FILES", 60);
    let start = number("DEPAPER_FUZZ_START", 1);
    let names = depaper_test_documents::names();
    let names: Vec<_> = names
        .filter(|name| name.ends_with(".pdf") && !name.contains("long"))
        .collect();
    let values: [&[u8]; 12] = [
        b"0",
        b"-1",
        b"99999999999",
        b"null",
        b"<<",
        b">>",
        b"[",
        b"]",
        b"(",
        b"/",
        b"1 0 R",
        b"\0",
    ];
    let mut files = Vec::new();
    for round in start..start + count {
        let mut random = Random((round as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let name = names[random.below(names.len())];
        let mut content = sample(name).facts.content.clone();
        for _ in 0..=random.below(6) {
            let at = random.below(content.len());
            match random.below(4) {
                0 => content[at] = random.below(256) as u8,
                1 => {
                    let value = values[random.below(values.len())];
                    let end = (at + value.len()).min(content.len());
                    content.splice(at..end, value.iter().copied());
                }
                2 => {
                    let end = (at + random.below(200)).min(content.len());
                    content.drain(at..end);
                }
                _ => {
                    let end = (at + random.below(2000)).min(content.len());
                    let part = content[at..end].to_vec();
                    let to = random.below(content.len());
                    content.splice(to..to, part);
                }
            }
        }
        let name: &'static str = Box::leak(format!("{round}-{name}").into_boxed_str());
        files.push((name, content));
    }
    check("changed-documents", files, Source::Pdf);
}

/// Each part has ten references to the one before it, so nine levels are a
/// thousand million drawings.
fn levels(part: &str, copy: &str, sign: &str) -> String {
    let level = |number: usize| {
        let copy = copy.replace("ID", &format!("a{}{sign}", number - 1));
        let entries = r#"width="9" height="9" markerWidth="9" markerHeight="9""#;
        let copies = copy.repeat(10);
        format!(r#"<{part} id="a{number}{sign}" {entries}>{copies}</{part}>"#)
    };
    let levels: String = (1..=9).map(level).collect();
    let last = copy.replace("ID", &format!("a9{sign}"));
    format!(r#"<g id="a0{sign}"><path d="M0 0h9v9z"/></g>{levels}{last}"#)
}

/// Contents of logos in the format SVG, each with one trap.
fn drawings() -> Vec<(&'static str, String)> {
    let rect = |entry: &str| format!(r#"<rect width="9" height="9" {entry}/>"#);
    let mask = rect(r#"mask="url(#ID)""#);
    let nested = |start: &str, count: usize| {
        let part = start[1..].split(' ').next().unwrap();
        start.repeat(count) + &rect("") + &format!("</{part}>").repeat(count)
    };
    let filter = |content: &str| {
        let used = rect(r#"filter="url(#f)""#);
        format!(r#"<filter id="f">{content}</filter>{used}"#)
    };
    let rows = compressed(&vec![0; 2_000 * (1 + 3 * 10_000)]);
    let photo = BASE64_STANDARD.encode(png(10_000, 2_000, &rows));
    let photo =
        format!(r#"<image id="a" width="9" height="9" href="data:image/png;base64,{photo}"/>"#);
    let huge = BASE64_STANDARD.encode(png(40_000, 40_000, &zeros(1)));
    vec![
        ("use", levels("g", r##"<use href="#ID"/>"##, "")),
        // A browser keeps these spaces as a part of the name.
        ("use-space", levels("g", r##"<use href="#ID"/>"##, "\u{a0}")),
        ("mask", levels("mask", &mask, "")),
        ("mask-space", levels("mask", &mask, "\u{2003}")),
        (
            "clip",
            levels("clipPath", &rect(r#"clip-path="url(#ID)""#), ""),
        ),
        (
            "pattern",
            levels("pattern", &rect(r#"fill="url(#ID)""#), ""),
        ),
        (
            "marker",
            levels(
                "marker",
                r#"<path d="M0 0h5v5" marker-mid="url(#ID)"/>"#,
                "",
            ),
        ),
        (
            "itself",
            r##"<g id="a"><use href="#a"/><path d="M0 0h9v9z"/></g>"##.into(),
        ),
        (
            "two-in-a-circle",
            format!(
                r##"<mask id="a"><use href="#b"/></mask><g id="b"><g mask="url(#a)"/></g>{}"##,
                rect(r#"mask="url(#a)""#)
            ),
        ),
        ("deep", nested("<g>", 100_000)),
        ("deep-layers", nested(r#"<g opacity="0.9">"#, 190)),
        (
            "tiny-tiles",
            format!(
                r#"<pattern id="a" width="1e-6" height="1e-6" patternUnits="userSpaceOnUse">{}</pattern>{}"#,
                rect(""),
                rect(r#"fill="url(#a)""#)
            ),
        ),
        (
            "tiny-dashes",
            r#"<path d="M0 0h9" stroke="red" stroke-dasharray="1e-7"/>"#.into(),
        ),
        (
            "many-layers",
            rect(r#"opacity="0.9" style="mix-blend-mode:multiply""#).repeat(20_000),
        ),
        (
            "many-rules",
            format!(
                "<style>{}</style>{}",
                "g *{x:1}".repeat(60_000),
                "<g/>".repeat(100_000)
            ),
        ),
        (
            "blur",
            filter(&r#"<feGaussianBlur stdDeviation="1e9"/>"#.repeat(1000)),
        ),
        (
            "morphology",
            filter(r#"<feMorphology operator="dilate" radius="1e6"/>"#),
        ),
        (
            "noise",
            filter(&r#"<feTurbulence numOctaves="1000000" baseFrequency="9"/>"#.repeat(100)),
        ),
        (
            "photo",
            format!("{photo}{}", r##"<use href="#a"/>"##.repeat(5_000)),
        ),
        (
            "huge-photo",
            format!(r#"<image width="9" height="9" href="data:image/png;base64,{huge}"/>"#),
        ),
        ("text", format!("<text>{}</text>", "Text ".repeat(400_000))),
        (
            "coordinates",
            r#"<path d="M-1e38 -1e38L1e38 1e38L1e38 -1e38z" stroke="red" stroke-width="1e38"/>"#
                .into(),
        ),
    ]
}

#[test]
fn a_hostile_drawing_ends_only_its_own_call() {
    let processing = processing(|_, limits| limits.short_at_once = 4);
    let logo = |file: &str| processing.logo(file.as_bytes(), None, &Stop::default());
    let file = |content: &str| {
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9">{content}</svg>"#)
    };
    let mut files: Vec<_> = drawings()
        .into_iter()
        .map(|(name, content)| (name, file(&content)))
        .collect();
    // Each entity has ten of the one before it.
    let entity = |number: usize| {
        let ten = format!("&a{};", number - 1).repeat(10);
        format!(r#"<!ENTITY a{number} "{ten}">"#)
    };
    let entities: String = (1..=9).map(entity).collect();
    let text = file("<text>&a9;</text>");
    files.push((
        "entities",
        format!(r#"<!DOCTYPE svg [<!ENTITY a0 "a">{entities}]>{text}"#),
    ));
    let check = |(name, file): &(&str, String)| {
        let start = Instant::now();
        let result = logo(file);
        let needed = start.elapsed();
        let is_right = matches!(
            result,
            Ok(_)
                | Err(Error::File(
                    FileError::SvgNotAllowed { .. } | FileError::Damaged { .. }
                ))
        );
        let end = result.map_or_else(|error| error.to_string(), |_| "a picture".into());
        assert!(is_right, "{name}: {end}");
        assert!(
            needed < Duration::from_secs(15),
            "{name}: {needed:?}, {end}"
        );
    };
    // Each file uses one processor and up to 1 GB of memory.
    for four in files.chunks(4) {
        std::thread::scope(|scope| {
            for one in four {
                scope.spawn(|| check(one));
            }
        });
    }
    let usual = logo(&file(r#"<path d="M0 0h9v9z"/>"#)).unwrap();
    assert_eq!(usual.kind, depaper_processing::LogoKind::Png);
}
