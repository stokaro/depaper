//! Mails: the text, the pages of each layout, and the lines of the header.

use std::path::{Path, PathBuf};

use depaper_processing::{
    Error, FileError, Limits, MailLayout, MailPages, Missing, Output, Processed, Processing,
    Result, Stop,
};
use depaper_test_documents::mail::{self, ONLY_HTML, ONLY_PLAIN};
use depaper_test_documents::office::picture;
use jiff::tz::{TimeZone, offset};

use crate::common::*;

pub const MAIL: &str = "message/rfc822";

fn write(test: &str, content: &[u8]) -> PathBuf {
    let file = folder(&format!("mail-{test}")).join("a mail.eml");
    std::fs::write(&file, content).unwrap();
    file
}

fn process(test: &str, content: &[u8], layout: MailLayout, zone: TimeZone) -> Result<Processed> {
    let file = write(test, content);
    // The type comes from the content, as in an import. No setting refuses mails.
    let identified = PROCESSING.identify(&file, "mail", false, &Stop::default());
    assert_eq!(identified.unwrap().media_type, MAIL);
    let pages = MailPages { layout, zone };
    PROCESSING.process_mail(&file, &pages, &settings(|_| {}), &Stop::default())
}

pub fn draw_with(processing: &Processing, file: &Path) -> Result<Processed> {
    let pages = MailPages {
        layout: MailLayout::HeaderFirst,
        zone: TimeZone::UTC,
    };
    processing.process_mail(file, &pages, &settings(|_| {}), &Stop::default())
}

/// A mail with only this HTML, and with a picture for `cid:own@example.test`.
fn with_html(html: &str) -> Vec<u8> {
    let picture = mail::base64(&picture()).replace('\n', "\r\n");
    format!(
        "From: ada@example.test\r\nSubject: Hello\r\nMIME-Version: 1.0\r\n\
         Content-Type: multipart/related; boundary=b\r\n\r\n--b\r\n\
         Content-Type: text/html; charset=utf-8\r\n\r\n{html}\r\n--b\r\n\
         Content-Type: image/png\r\nContent-ID: <own@example.test>\r\n\
         Content-Transfer-Encoding: base64\r\n\r\n{picture}\r\n--b--\r\n"
    )
    .into_bytes()
}

/// Mails that try to run something, to load something from a server, or to show a file of
/// the server. Everything in them is invented, and the scripts do nothing.
pub fn lures(secret: &Path) -> Vec<(&'static str, &'static str, Vec<u8>)> {
    let file = secret.display();
    let server = "http://127.0.0.1:9";
    let pictures: String = [
        format!("<img src='{server}/a.png'>"),
        format!("<img srcset='{server}/b.png 1x' lowsrc='{server}/c.png'>"),
        format!(
            "<img src='ht&#x09;tp{}'><img src='{}'>",
            &server[4..],
            &server[5..]
        ),
        format!("<body background='{server}/f.png'><td background='{server}/g.png'>"),
        format!("<video poster='{server}/h.png' src='{server}/i.mp4'><embed src='{server}/j'>"),
        format!("<object data='{server}/k'></object><input type=image src='{server}/l.png'>"),
        format!("<svg><image href='{server}/m.png'/></svg><img src='cid:drawing@example.test'>"),
    ]
    .concat();
    let styles = format!(
        "<link rel=stylesheet href='{server}/a.css'><style>@import url({server}/b.css);\
         @font-face{{font-family:x;src:url({server}/c.ttf)}} p{{background:url({server}/d.png)}}\
         </style><p style='background:url({server}/e.png);font:12px url({server}/f)'>words</p>"
    );
    let files = format!(
        "<img src='{file}'><img src='file://{file}'><img src='cid:{file}'><img src='part-0'>\
         <iframe src='file://{file}'></iframe><object data='{file}'></object><embed src='{file}'>\
         <link rel=stylesheet href='{file}'><style>@import '{file}';</style>\
         <p style='background:url(file://{file})'>words</p><a href='file://{file}'>link</a>"
    );
    let scripts = format!(
        "<script>open('{server}')</script><script src='{server}/a.js'></script>\
         <p onclick=\"open('{server}')\">words</p><svg onload='x()'><script>x()</script></svg>\
         <meta http-equiv=refresh content='0;url={server}'><base href='{server}'>\
         <iframe srcdoc='<img src={server}/b.png>'></iframe><a href='javascript:x()'>link</a>"
    );
    let drawing = format!(
        "\r\n--b\r\nContent-Type: image/svg+xml\r\nContent-ID: <drawing@example.test>\r\n\r\n\
         <svg xmlns='http://www.w3.org/2000/svg'><image href='{server}/n.png'/>\
         <image href='{file}'/></svg>\r\n--b\r\n"
    );
    let with_drawing = String::from_utf8(with_html(&pictures)).unwrap();
    let with_drawing = with_drawing.replacen(
        "\r\n--b\r\nContent-Type: image/png",
        &format!("{drawing}Content-Type: image/png"),
        1,
    );
    vec![
        ("mail-pictures.eml", MAIL, with_drawing.into_bytes()),
        ("mail-styles.eml", MAIL, with_html(&styles)),
        ("mail-files.eml", MAIL, with_html(&files)),
        ("mail-scripts.eml", MAIL, with_html(&scripts)),
        ("mail-order.eml", MAIL, mail::order()),
    ]
}

/// The text of each page of the archive file.
fn pages(processed: &Processed) -> Vec<String> {
    let archive = assert_archive(processed, Output::PdfA2);
    let seen = see(&archive);
    for page in &seen.pages {
        assert_near(page.width, 595.3, 0.5);
        assert_near(page.height, 841.9, 0.5);
    }
    let pages = seen.pages.iter();
    pages.map(|page| texts(&page.words).join(" ")).collect()
}

#[test]
fn a_mail_has_its_header_its_words_and_its_pictures() {
    let content = mail::order();
    let zone = TimeZone::fixed(offset(1));
    let processed = process("order", &content, MailLayout::HeaderFirst, zone).unwrap();
    assert_eq!(
        processed.text,
        "Subject: Your order 4711\n\n\
         From: Bürobedarf Beispiel <shop@example.test>\n\n\
         To: Erika Beispiel <erika@example.test>, scans@example.test\n\n\
         CC: office@example.test\n\n\
         Attachments: (72 Bytes), invoice.pdf (1.55 KiB)\n\n\
         HTML content: Order sent Bürobedarf Beispiel Hello Erika, your order 4711 is on its way. \
         Htmlword Item Pieces Price Paper A4, 500 sheets, white 2 9.98 € Pens 1 3.49 € Follow the \
         order\n\n\
         Hello Erika, your order 4711 is on its way. Plainword You can follow it here: \
         https://shop.example.test/orders/4711?view=all."
            .replace(
                "72 Bytes",
                &format!("{} Bytes", picture_size(&processed.text))
            )
    );
    assert_eq!(processed.created.as_deref(), Some("2026-02-03T10:05:00Z"));
    assert_eq!(processed.missing, [Missing::PicturesOnServers { count: 1 }]);
    assert_eq!(processed.page_count, Some(2));

    let [header, message] = &pages(&processed)[..] else {
        panic!("not two pages")
    };
    for words in [
        "Your order 4711",
        "2026-02-03 11:05",
        "Bürobedarf Beispiel <shop@example.test>",
        "Erika Beispiel <erika@example.test>, scans@example.test",
        "office@example.test",
        "invoice.pdf (1.55 KiB)",
        ONLY_PLAIN,
    ] {
        assert!(header.contains(words), "{words}: {header}");
    }
    assert!(!header.contains(ONLY_HTML), "{header}");
    for words in [
        ONLY_HTML,
        "Paper A4, 500 sheets, white 2 9.98 €",
        "Logo of the shop",
    ] {
        assert!(message.contains(words), "{words}: {message}");
    }
    assert!(!message.contains(ONLY_PLAIN), "{message}");

    let archive = processed.archive.as_ref().unwrap();
    let file = archive.to_str().unwrap();
    let list =
        |program: &str, option: &str| String::from_utf8(run(program, &[option, file])).unwrap();
    // The picture of the mail, and not the one of the server.
    assert_eq!(list("pdfimages", "-list").lines().skip(2).count(), 1);
    let links = list("pdfinfo", "-url");
    for link in [
        "mailto:erika@example.test",
        "https://shop.example.test/orders/4711?view=all\n",
        "https://shop.example.test/orders/4711\n",
    ] {
        assert!(links.contains(link), "{link}: {links}");
    }
    // The dark line of the shop, and the red picture.
    let has = |[red, green, blue]: [u8; 3]| {
        let near = |one: u8, other: u8| one.abs_diff(other) < 12;
        let pages = draw(archive, 50, false);
        let mut pixels = pages[1].pixels.chunks(3);
        pixels.any(|pixel| near(pixel[0], red) && near(pixel[1], green) && near(pixel[2], blue))
    };
    assert!(has([0x11, 0x44, 0x88]) && has([200, 30, 30]));
}

/// The library that packs the picture can find a shorter form one day.
fn picture_size(text: &str) -> &str {
    let (_, rest) = text.split_once("Attachments: (").unwrap();
    rest.split_once(" Bytes").unwrap().0
}

#[test]
fn the_layout_decides_about_the_pages() {
    let content = mail::order();
    let kinds = |layout| {
        let processed = process(&format!("{layout:?}"), &content, layout, TimeZone::UTC);
        let processed = processed.unwrap();
        // The text is the same in each layout.
        assert!(processed.text.contains(ONLY_HTML) && processed.text.contains(ONLY_PLAIN));
        let is_about_pages = |part: &Missing| matches!(part, Missing::WordsOnlyInText(_));
        assert!(!processed.missing.iter().any(is_about_pages), "{layout:?}");
        let kind = |page: &String| match (page.contains(ONLY_HTML), page.contains(ONLY_PLAIN)) {
            (true, false) => "message",
            (false, true) => "header",
            _ => panic!("{page}"),
        };
        pages(&processed).iter().map(kind).collect::<Vec<_>>()
    };
    assert_eq!(kinds(MailLayout::HeaderFirst), ["header", "message"]);
    assert_eq!(kinds(MailLayout::HtmlFirst), ["message", "header"]);
    assert_eq!(kinds(MailLayout::OnlyHtml), ["message"]);
    assert_eq!(kinds(MailLayout::OnlyHeader), ["header"]);
}

#[test]
fn a_mail_without_html_shows_its_text_in_each_layout() {
    let content = b"From: ada@example.test\r\nTo: bob@example.test\r\nSubject: <i>x</i> & y\r\n\
        Date: Fri, 01 Mar 2024 23:30:00 -0500\r\n\r\nFirst line\r\n\r\n  <b>second</b>  line\r\n";
    for layout in [
        MailLayout::HeaderFirst,
        MailLayout::HtmlFirst,
        MailLayout::OnlyHtml,
        MailLayout::OnlyHeader,
    ] {
        let name = format!("plain-{layout:?}");
        let processed = process(&name, content, layout, TimeZone::UTC).unwrap();
        assert_eq!(
            processed.text,
            "Subject: <i>x</i> & y\n\nFrom: ada@example.test\n\nTo: bob@example.test\n\n\
             First line <b>second</b> line"
        );
        assert_eq!(processed.missing, []);
        let pages = pages(&processed);
        let [page] = &pages[..] else {
            panic!("{pages:?}")
        };
        for words in [
            "<i>x</i> & y",
            "2024-03-02 04:30",
            "First line",
            "<b>second</b> line",
        ] {
            assert!(page.contains(words), "{layout:?}: {words}: {page}");
        }
    }
}

/// A person could take the document for complete.
#[test]
fn a_mail_without_a_sender_is_refused() {
    let content = b"To: bob@example.test\r\nSubject: Hello\r\nReceived: from a by b\r\n\
        Date: Fri, 01 Mar 2024 23:30:00 -0500\r\n\r\nText\r\n";
    let refused = process("no-sender", content, MailLayout::HeaderFirst, TimeZone::UTC);
    let error = refused.unwrap_err();
    assert_eq!(error, Error::File(FileError::MailWithoutSender));
    assert_eq!(
        error.to_string(),
        "the mail has no sender, and a message always has one"
    );

    let file = write("no-mail", b"Only a text\r\n");
    let pages = MailPages {
        layout: MailLayout::HeaderFirst,
        zone: TimeZone::UTC,
    };
    let refused = PROCESSING.process_mail(&file, &pages, &settings(|_| {}), &Stop::default());
    let error = refused.unwrap_err().to_string();
    assert_eq!(
        error,
        "Depaper cannot read this file: it does not begin with the header of a mail"
    );
}

/// Nothing of a script or a frame is on the pages, and a link leads only to a page or an
/// address.
#[test]
fn a_mail_with_hostile_html_shows_its_words_and_nothing_else() {
    let secret = folder("mail-secret").join("secret.png");
    std::fs::write(&secret, picture()).unwrap();
    for (name, _, content) in lures(&secret).into_iter().take(4) {
        let processed = process(name, &content, MailLayout::OnlyHtml, TimeZone::UTC).unwrap();
        let text = pages(&processed).join(" ");
        let words = match name {
            "mail-pictures.eml" => "",
            "mail-styles.eml" => "words",
            _ => "words link",
        };
        assert_eq!(text, words, "{name}");
        let file = processed.archive.as_ref().unwrap().to_str().unwrap();
        let list = |program: &str, option: &str| {
            let list = String::from_utf8(run(program, &[option, file])).unwrap();
            list.lines().skip(1).collect::<Vec<_>>().join("\n")
        };
        assert_eq!(
            list("pdfimages", "-list").lines().skip(1).count(),
            0,
            "{name}"
        );
        assert_eq!(list("pdfinfo", "-url"), "", "{name}");
        let servers = processed.missing.iter().find_map(|part| match part {
            Missing::PicturesOnServers { count } => Some(*count),
            _ => None,
        });
        assert_eq!(
            servers,
            (name == "mail-pictures.eml").then_some(3),
            "{name}"
        );
    }
}

/// HTML can be open at each end, or go on without one.
#[test]
fn damaged_and_endless_html_ends_only_its_own_import() {
    let open = "<table><tr><td><b><i>first words <div <div x='";
    let crossed = "<b><table><i><tr><p></b><td></i><table></tr><td></table>x</p></td></table>";
    let deep = |tag: &str| format!("{}last words", tag.repeat(30_000));
    for (name, html, words) in [
        ("open", open.to_owned(), "first words"),
        (
            "ends",
            "</p></table></body></html>first</div></b> words".into(),
            "first words",
        ),
        ("crossed", crossed.repeat(50) + "last words", "last words"),
        ("deep-boxes", deep("<div>"), "last words"),
        ("deep-tables", deep("<table><tr><td>"), "last words"),
        ("deep-fonts", deep("<font size=2>"), "last words"),
        (
            "many-ends",
            format!("last words{}", "</p>".repeat(100_000)),
            "last words",
        ),
        (
            "large-cell",
            "<table><tr><td colspan=999999999 rowspan=999999999>last words".into(),
            "last words",
        ),
        (
            "large-font",
            "<p style='font-size:1e38px;margin-top:1e30px'>last words".into(),
            "last words",
        ),
    ] {
        let content = with_html(&html);
        let processed = process(name, &content, MailLayout::OnlyHtml, TimeZone::UTC).unwrap();
        let text = pages(&processed).join(" ");
        assert!(text.contains(words), "{name}: {text}");
    }

    let limited = processing(|_, limits: &mut Limits| {
        limits.memory = 256 << 20;
        limits.office_time = std::time::Duration::from_secs(10);
    });
    for (name, html) in [
        ("long-text", "word ".repeat(2_000_000)),
        ("long-word", "w".repeat(5_000_000)),
    ] {
        let refused = draw_with(&limited, &write(name, &with_html(&html))).unwrap_err();
        let is_limit = matches!(
            refused,
            Error::File(FileError::OfficeTooSlow { .. } | FileError::OfficeTooLarge { .. })
        );
        assert!(is_limit, "{name}: {refused}");
    }
    draw_with(&limited, &write("after-the-long-ones", &mail::order())).unwrap();
}

/// Newsletters have a column beside several rows. The library that draws the pages does not
/// divide it, and the end of a long one would stand below the paper.
#[test]
fn a_column_beside_several_rows_goes_on_on_the_next_page() {
    let entries: Vec<_> = (0..90).map(|number| format!("Entry{number}")).collect();
    let column: String = entries
        .iter()
        .map(|entry| format!("<p>{entry}</p>"))
        .collect();
    let html = format!(
        "<table width=600><tr><td>First</td><td rowspan=2><table><tr><td>{column}</td></tr>\
         </table></td></tr><tr><td>Second</td></tr></table>"
    );
    let content = with_html(&html);
    let processed = process("column", &content, MailLayout::OnlyHtml, TimeZone::UTC).unwrap();
    assert_eq!(processed.missing, []);
    // This program leaves out what is outside of the paper.
    let text = pages(&processed).join(" ");
    let words: Vec<_> = text.split(' ').collect();
    for word in entries
        .iter()
        .map(String::as_str)
        .chain(["First", "Second"])
    {
        assert!(words.contains(&word), "{word}: {text}");
    }
}

/// PostgreSQL stores no text with this sign.
#[test]
fn a_mail_has_no_nul_in_its_text() {
    let content = b"From: ada@example.test\r\nMIME-Version: 1.0\r\n\
        Content-Type: text/plain; charset=utf-8\r\n\
        Content-Transfer-Encoding: base64\r\n\r\nVwBvAHIAZABzAA==\r\n";
    let processed = process("nul", content, MailLayout::HeaderFirst, TimeZone::UTC).unwrap();
    assert!(processed.text.ends_with("Words"), "{:?}", processed.text);
    assert!(!processed.text.contains('\0'), "{:?}", processed.text);
}

/// A list of Outlook. The spaces after the point have a font of their own, and in the font
/// of the point they would be Euro signs.
#[test]
fn a_list_of_outlook_has_no_strange_signs() {
    let point = "<p style='margin-left:36.0pt;text-indent:-18.0pt'><![if !supportLists]>\
        <span style='font-family:Symbol'>\u{b7}<span style='font:7.0pt \"Times New Roman\"'>\
        &nbsp;&nbsp;&nbsp;&nbsp;&nbsp; </span></span><![endif]>Oak door</p>";
    let content = with_html(&point.repeat(2));
    let processed = process("outlook", &content, MailLayout::OnlyHtml, TimeZone::UTC).unwrap();
    let text = pages(&processed).join(" ");
    assert_eq!(text.matches("Oak door").count(), 2, "{text}");
    assert!(!text.contains('\u{20ac}'), "{text}");
}

/// The limits are the ones of office files, and the reason does not call the mail
/// an office file.
#[test]
fn a_mail_that_needs_too_much_ends_at_its_limit() {
    let file = write("slow", &mail::order());
    let pages = MailPages {
        layout: MailLayout::HeaderFirst,
        zone: TimeZone::UTC,
    };
    let limited = processing(|_, limits: &mut Limits| {
        limits.office_time = std::time::Duration::from_millis(1);
    });
    let refused = limited.process_mail(&file, &pages, &settings(|_| {}), &Stop::default());
    let error = refused.unwrap_err();
    assert_eq!(error, Error::File(FileError::OfficeTooSlow { seconds: 0 }));
    assert!(
        error.to_string().contains("office files and mails"),
        "{error}"
    );
}

#[test]
fn the_details_of_a_mail_are_the_lines_of_its_header() {
    let read = |test: &str, content: &[u8]| {
        let files = [(write(test, content), MAIL.to_owned())];
        let zone = TimeZone::get("Europe/Berlin").unwrap();
        let mut read = PROCESSING
            .properties(&files, &zone, &Stop::default())
            .unwrap();
        let list = read.remove(0).unwrap().into_iter();
        list.map(|property| {
            assert_eq!(property.namespace, "");
            (property.prefix, property.key, property.value)
        })
        .collect::<Vec<_>>()
    };
    let line = |prefix: &str, key: &str, value: &str| {
        (prefix.to_owned(), key.to_owned(), value.to_owned())
    };
    let content = b"Received: from a\r\n by b\r\nReceived: from c by d\r\n\
        From: =?utf-8?q?B=C3=BCro?= <shop@example.test>\r\nTo: bob@example.test\r\n\
        Date: Fri, 01 Mar 2024 23:30:00 -0500\r\nX-Number: 47\r\n\r\nText\r\n";
    assert_eq!(
        read("details", content),
        [
            line("", "attachments", ""),
            line("", "date", "2024-03-01 23:30:00 UTC-05:00"),
            line("header", "date", "Fri, 01 Mar 2024 23:30:00 -0500"),
            line(
                "header",
                "from",
                "=?utf-8?q?B=C3=BCro?= <shop@example.test>"
            ),
            line("header", "received", "from a\r\n by b, from c by d"),
            line("header", "to", "bob@example.test"),
            line("header", "x-number", "47"),
        ]
    );
    let order = read("details-order", &mail::order());
    let attachments = &order[0].2;
    assert!(
        attachments.ends_with("Bytes), invoice.pdf(1.55 KiB)"),
        "{attachments}"
    );

    let without_zone = b"From: ada@example.test\r\nTo: bob@example.test\r\n\
        Date: Fri, 01 Mar 2024 23:30:00\r\n\r\nText\r\n";
    assert_eq!(
        read("details-zone", without_zone)[1],
        line("", "date", "2024-03-01 23:30:00 CET")
    );
    assert_eq!(read("details-none", b"Only a text"), []);
}
