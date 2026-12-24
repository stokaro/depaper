//! PDFs with a real digital signature. The key is new each time, and OpenSSL
//! makes the signature, so nothing of Depaper decides whether it is valid.

use std::fs;
use std::path::Path;
use std::process::Command;

/// Enough for a signature with one certificate, in hexadecimal digits.
const ROOM: usize = 8000;

/// One page with this content, and with the signature over the whole file.
/// `picture` is a JPEG file with its width and height, and has the name `I`.
pub fn signed_pdf(folder: &Path, content: &str, picture: Option<(&[u8], u32, u32)>) -> Vec<u8> {
    let (picture, width, height) = picture.unwrap_or((b"", 1, 1));
    let stream = |entries: &str, data: &[u8]| {
        let start = format!("<<{entries}/Length {}>>stream\n", data.len());
        [start.as_bytes(), data, b"\nendstream"].concat()
    };
    let signature = format!(
        "<</Type/Sig/Filter/Adobe.PPKLite/SubFilter/adbe.pkcs7.detached\
         /ByteRange[0 {0} {0} {0}]/Contents<{1}>>>",
        "0000000000",
        "0".repeat(ROOM)
    );
    let objects: [Vec<u8>; 8] = [
        b"<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[7 0 R]/SigFlags 3>>>>".into(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1>>".into(),
        b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Annots[7 0 R]/Contents 4 0 R\
          /Resources<</Font<</F 5 0 R>>/XObject<</I 6 0 R>>>>>>"
            .into(),
        stream("", content.as_bytes()),
        b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>".into(),
        stream(
            &format!(
                "/Type/XObject/Subtype/Image/Width {width}/Height {height}/BitsPerComponent 8\
                 /ColorSpace/DeviceRGB/Filter/DCTDecode"
            ),
            picture,
        ),
        b"<</Type/Annot/Subtype/Widget/FT/Sig/T(Signature)/Rect[0 0 0 0]/F 2/P 3 0 R/V 8 0 R>>"
            .into(),
        signature.into_bytes(),
    ];
    let mut file = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for (index, object) in objects.iter().enumerate() {
        table += &format!("{:010} 00000 n \n", file.len());
        file.extend(format!("{} 0 obj\n", index + 1).bytes());
        file.extend(object);
        file.extend(b"\nendobj\n");
    }
    let start = file.len();
    file.extend(table.bytes());
    let size = objects.len() + 1;
    let end = format!("trailer\n<</Size {size}/Root 1 0 R>>\nstartxref\n{start}\n%%EOF\n");
    file.extend(end.bytes());

    // The signature covers everything except its own digits.
    let place = |part: &[u8]| {
        let mut parts = file.windows(part.len());
        parts.position(|other| other == part).unwrap()
    };
    let from = place(b"/Contents<00") + "/Contents".len();
    let to = from + ROOM + 2;
    let range = place(b"/ByteRange[") + "/ByteRange[".len();
    let numbers = format!("0 {from:010} {to:010} {:010}", file.len() - to);
    file[range..range + numbers.len()].copy_from_slice(numbers.as_bytes());
    let covered = [&file[..from], &file[to..]].concat();
    for (at, digit) in (from + 1..).zip(signature_of(folder, &covered)) {
        file[at] = digit;
    }
    file
}

fn signature_of(folder: &Path, covered: &[u8]) -> Vec<u8> {
    let path = |name: &str| folder.join(name).to_str().unwrap().to_owned();
    let (data, key, certificate) = (path("covered"), path("key.pem"), path("certificate.pem"));
    let signature = path("signature");
    fs::write(&data, covered).unwrap();
    let openssl = |arguments: &str, files: &[&str]| {
        let mut command = Command::new("openssl");
        command.args(arguments.split(' ')).args(files);
        let output = command.output().unwrap();
        let messages = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{messages}");
    };
    openssl(
        "req -x509 -newkey rsa:2048 -nodes -days 2 -subj /CN=Test",
        &["-keyout", &key, "-out", &certificate],
    );
    openssl(
        "cms -sign -binary -md sha256 -outform DER",
        &[
            "-in",
            &data,
            "-signer",
            &certificate,
            "-inkey",
            &key,
            "-out",
            &signature,
        ],
    );
    let signature = fs::read(signature).unwrap();
    assert!(signature.len() * 2 <= ROOM);
    let digits = signature.iter().map(|byte| format!("{byte:02x}"));
    digits.collect::<String>().into_bytes()
}

/// Asks poppler whether the signature fits the file.
pub fn is_valid(folder: &Path, content: &[u8]) -> bool {
    let file = folder.join("signed.pdf");
    fs::write(&file, content).unwrap();
    let mut command = Command::new("pdfsig");
    let output = command.arg("-nocert").arg(file).output().unwrap();
    let answer = String::from_utf8_lossy(&output.stdout);
    answer.contains("Signature is Valid") && answer.contains("Total document signed")
}
