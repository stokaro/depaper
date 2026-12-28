//! Invented messages for rendering and import tests.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

/// Words of the plain text that the HTML does not have, and the other way round.
pub const ONLY_PLAIN: &str = "Plainword";
pub const ONLY_HTML: &str = "Htmlword";

/// Has the same message as plain text and as HTML. The HTML has tables in a
/// table, a style sheet, a picture that comes with the mail, and one that is on a
/// server. A PDF is attached.
///
/// It was sent on 3 February 2026 at 11:05 in Berlin.
#[must_use]
pub fn order() -> Vec<u8> {
    // Keep the original placeholder and size for the renderer tests.
    order_with_attachment(&[b'%'; 1590])
}

fn order_with_attachment(invoice: &[u8]) -> Vec<u8> {
    let header = [
        "From: =?utf-8?q?B=C3=BCrobedarf_Beispiel?= <shop@example.test>",
        "To: Erika Beispiel <erika@example.test>, scans@example.test",
        "Cc: office@example.test",
        "Subject: Your order 4711",
        "Date: Tue, 03 Feb 2026 11:05:00 +0100",
        "Message-ID: <4711@example.test>",
        "MIME-Version: 1.0",
        "Content-Type: multipart/mixed; boundary=outer",
    ];
    let html = format!(
        r##"<!DOCTYPE html>
<html><head><title>Order sent</title><style type="text/css">
body {{ background: #eeeeee; font-family: "Segoe UI", Arial, sans-serif }}
.head {{ background-color: #114488; color: #ffffff; font-size: 20px }}
td.price {{ text-align: right }}
@media (max-width: 600px) {{ .head {{ font-size: 12px }} }}
</style></head>
<body bgcolor="#eeeeee">
<table width="100%"><tr><td align="center">
<table width="600" bgcolor="#ffffff" cellpadding="8">
<tr><td class="head" colspan="3">B&uuml;robedarf Beispiel</td></tr>
<tr><td colspan="3"><p>Hello Erika,</p><p>your order <b>4711</b> is on its way. {ONLY_HTML}</p>
<p><img src="cid:box@example.test" alt="A box" width="120" height="60"></p></td></tr>
<tr><th align="left">Item</th><th>Pieces</th><th>Price</th></tr>
<tr><td>Paper A4, 500 sheets, white</td><td align="center">2</td><td class="price">9.98&nbsp;&euro;</td></tr>
<tr><td>Pens</td><td align="center">1</td><td class="price">3.49&nbsp;&euro;</td></tr>
<tr><td colspan="3"><a href="https://shop.example.test/orders/4711">Follow the order</a>
<img src="https://shop.example.test/logo.png" alt="Logo of the shop"></td></tr>
</table></td></tr></table>
</body></html>"##
    );
    let plain = format!(
        "Hello Erika,\n\nyour order 4711 is on its way. {ONLY_PLAIN}\n\
         You can follow it here: https://shop.example.test/orders/4711?view=all.\n"
    );
    let parts = [
        "--outer",
        "Content-Type: multipart/related; boundary=middle",
        "",
        "--middle",
        "Content-Type: multipart/alternative; boundary=inner",
        "",
        "--inner",
        "Content-Type: text/plain; charset=utf-8",
        "",
        &plain,
        "--inner",
        "Content-Type: text/html; charset=utf-8",
        "",
        &html,
        "--inner--",
        "--middle",
        "Content-Type: image/png",
        "Content-Transfer-Encoding: base64",
        "Content-ID: <box@example.test>",
        "",
        &base64(&crate::office::picture()),
        "--middle--",
        "--outer",
        "Content-Type: application/pdf; name=invoice.pdf",
        "Content-Transfer-Encoding: base64",
        "Content-Disposition: attachment; filename=invoice.pdf",
        "",
        &base64(invoice),
        "--outer--",
        "",
    ];
    let mail = format!("{}\n\n{}", header.join("\n"), parts.join("\n"));
    mail.replace('\n', "\r\n").into_bytes()
}

/// Mail for a file import, including a real PDF and a sealed message with
/// no key. The date on the second cabinet message is deliberately unreadable.
#[must_use]
pub fn samples() -> [(&'static str, Vec<u8>); 4] {
    let plain = |color: &str, date: &str| {
        format!(
            "From: Store <store@example.test>\r\n\
                 To: Archive <archive@example.test>\r\n\
                 Subject: Cabinet check\r\n\
                 Date: {date}\r\n\
                 Message-ID: <{color}@example.test>\r\n\
                 MIME-Version: 1.0\r\n\
                 Content-Type: text/plain; charset=us-ascii\r\n\r\n\
                 {color} cabinet on the second floor.\r\n"
        )
        .into_bytes()
    };
    let data = include_str!("../files/mail/envelope.b64")
        .lines()
        .collect::<Vec<_>>()
        .join("\r\n");
    let sealed = format!(
        "From: Lockers <lockers@example.test>\r\n\
                          To: Archive <archive@example.test>\r\n\
                          Subject: Locker assignment\r\n\
                          Date: Thu, 05 Feb 2026 10:00:00 +0000\r\n\
                          Message-ID: <sealed@example.test>\r\n\
                          MIME-Version: 1.0\r\n\
                          Content-Type: application/pkcs7-mime; smime-type=enveloped-data; name=smime.p7m\r\n\
                          Content-Transfer-Encoding: base64\r\n\r\n\
                          {data}\r\n"
    );
    [
        (
            "plain.eml",
            plain("Blue", "Wed, 04 Feb 2026 10:00:00 +0000"),
        ),
        (
            "order.eml",
            order_with_attachment(&crate::text_base_fonts().1),
        ),
        ("broken-date.eml", plain("Green", "not a date")),
        ("sealed.eml", sealed.into_bytes()),
    ]
}

/// In lines of 76 letters, as mails have it.
#[must_use]
pub fn base64(content: &[u8]) -> String {
    let text = STANDARD.encode(content);
    let lines = text.as_bytes().chunks(76).map(String::from_utf8_lossy);
    lines.collect::<Vec<_>>().join("\n")
}
