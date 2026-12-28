use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::Path;

use depaper_test_documents::letters::{Archive, Language, letters};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

// These numbers identify the models and their view permissions in a v3.6.3 export.
const DOCUMENT: u32 = 17;
const VIEW_DOCUMENT: u32 = 68;
const TAG: u32 = 16;
const VIEW_TAG: u32 = 64;
const DATE: &str = "2024-01-01T12:00:00Z";

pub fn write(folder: &Path, count: u32) -> io::Result<()> {
    if !matches!(count, 1_000 | 20_000 | 100_000) {
        return Err(io::Error::other("choose 1000, 20000 or 100000 documents"));
    }
    // Never open a previous run or an existing installation for writing.
    fs::create_dir(folder)?;
    for directory in ["originals", "thumbnails"] {
        fs::create_dir(folder.join(directory))?;
    }
    fs::write(folder.join("metadata.json"), b"{\"version\":\"3.6.3\"}\n")?;
    let mut file = BufWriter::new(File::create_new(folder.join("manifest.json"))?);
    file.write_all(b"[")?;
    let mut first = true;
    let mut append = |row: Value| -> io::Result<()> {
        if !first {
            file.write_all(b",\n")?;
        }
        first = false;
        serde_json::to_writer(&mut file, &row)?;
        Ok(())
    };
    for (model, kind, right) in [
        ("document", DOCUMENT, VIEW_DOCUMENT),
        ("tag", TAG, VIEW_TAG),
    ] {
        append(json!({"model": "contenttypes.contenttype", "pk": kind,
            "fields": {"app_label": "documents", "model": model}}))?;
        append(json!({"model": "auth.permission", "pk": right,
            "fields": {"content_type": kind, "codename": format!("view_{model}"),
                "name": format!("View {model}")}}))?;
    }
    for (id, name) in [(1, "sample-owner"), (2, "sample-reader")] {
        append(json!({"model": "auth.user", "pk": id, "fields": {
            "username": name, "password": "!", "last_login": null, "is_superuser": false,
            "is_staff": false, "is_active": true, "date_joined": DATE,
            "first_name": "", "last_name": "", "email": "", "groups": [],
            "user_permissions": [VIEW_DOCUMENT, VIEW_TAG]
        }}))?;
    }
    for id in 1..=100 {
        append(json!({"model": "documents.tag", "pk": id, "fields": {
            "name": format!("Sample {id:03}"), "owner": null, "color": "#4372ae",
            "match": "", "matching_algorithm": 0, "is_insensitive": true,
            "is_inbox_tag": false, "tn_parent": null
        }}))?;
    }

    // Reuse a small set of letterheads and previews. Each text has its own reference number.
    let household = Archive {
        language: Language::English,
        senders: 40,
        errors: 0,
        seed: 61,
    };
    let samples = letters(household, 128);
    let previews: Vec<_> = samples.iter().map(|letter| letter.thumbnail()).collect();
    for number in 0..count {
        let id = number + 1;
        let index = number as usize % samples.len();
        let sample = &samples[index];
        let body = format!("{}\nReference {id:07}\n", sample.text);
        let checksum: String = Sha256::digest(body.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let name = format!("{id:07}.txt");
        let original = format!("originals/{name}");
        let thumbnail = format!("thumbnails/{id:07}.webp");
        fs::write(folder.join(&original), &body)?;
        fs::write(folder.join(&thumbnail), &previews[index])?;
        let date = format!("2024-{:02}-{:02}", number / 28 % 12 + 1, number % 28 + 1);
        let at = format!("{date}T12:00:00Z");
        append(json!({
            "model": "documents.document", "pk": id,
            "__exported_file_name__": original, "__exported_thumbnail_name__": thumbnail,
            "fields": {
                "title": format!("{} {id:07}", sample.kind), "owner": 1, "content": body,
                "tags": [1 + number % 10, 11 + number / 10 % 30, 41 + number / 300 % 60],
                "mime_type": "text/plain", "page_count": 1, "checksum": checksum,
                "filename": name, "original_filename": name, "created": date, "modified": at,
                "added": at, "archive_serial_number": id, "correspondent": null,
                "storage_path": null, "document_type": null, "archive_checksum": null,
                "archive_filename": null, "deleted_at": null, "restored_at": null,
                "transaction_id": null, "root_document": null, "version_index": null, "version_label": null
            }
        }))?;
    }
    for id in 1..=10 {
        append(
            json!({"model": "guardian.userobjectpermission", "pk": id, "fields": {
                "content_type": DOCUMENT, "permission": VIEW_DOCUMENT, "user": 2,
                "object_pk": (id * (count / 10)).to_string()
            }}),
        )?;
    }
    file.write_all(b"]\n")?;
    file.flush()
}
