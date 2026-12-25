//! Documents with an archive file that are read again. `read_again.rs` has the
//! tests that need no engine.

pub mod kills;

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::time::Duration;

use depaper_core::{
    Actor, Document, DocumentDetails, DocumentInput, FileNames, FilePlace, ImportValues, Location,
    Moves, OldFiles, Renewals, SharingInput, StoragePath, StoragePathInput, Tag, TagInput, Trash,
    Unread, WhatAgain,
};
use depaper_database::System;
use depaper_database::sea_query::{Alias, Query};
use depaper_processing::{ArchiveFiles, MailLayout, Mode, Output, Stop};
use depaper_storage::{Folder, MediaStore};
use depaper_test_documents::mail;
use depaper_test_documents::office::{self, pack};

use crate::common::{TestDatabase, named};
use crate::files::OldDatabase;
use crate::importer::{Importer, Working, upload};
use crate::page_edits::{pdf, run};
use crate::program::program;
use crate::{has_archive_file, import_document, importer, programs, sample, stored, with_engines};

pub async fn read(working: &Working, documents: Vec<i64>, what: WhatAgain) -> usize {
    let renewals = Renewals::new(working.imports.clone());
    let stop = Stop::new();
    let counts = renewals.read_all(documents, what, 1, &stop, |_| ());
    counts.await.unwrap().done
}

async fn unread(working: &Working) -> Vec<i64> {
    let renewals = Renewals::new(working.imports.clone());
    let wanted = Unread {
        document: None,
        without_archive: true,
    };
    renewals.unread(wanted).await.unwrap()
}

async fn archive_file(importer: &Importer, id: i64) -> Option<String> {
    let system = Actor::system();
    let version = importer
        .test
        .archive
        .stored_version(&system, id, Some(id))
        .await;
    match version.unwrap().archive() {
        Some(Location::At(_, path)) => Some(path),
        _ => None,
    }
}

/// The notes about files that have to go.
pub async fn notes(importer: &Importer) -> Vec<(i64, String)> {
    let notes = Query::select()
        .columns(["file_id", "note"].map(Alias::new))
        .from(Alias::new("depaper_unfinished_removals"))
        .take();
    let mut connection = importer.test.database.connection().await.unwrap();
    connection.fetch_all(&notes).await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_scan_gets_an_archive_file_later() {
    let mut importer = importer().await;
    importer.settings.processing.archive_files = ArchiveFiles::Never;
    let working = importer.start().await;
    let scan = import_document(&importer, &working, "scan.pdf", &sample("scan-gray.pdf")).await;
    let id = scan.id;
    assert!(!has_archive_file(&scan));
    assert_eq!(unread(&working).await, [id]);
    working.stop().await;

    importer.settings.processing.archive_files = ArchiveFiles::Auto;
    let working = importer.start().await;
    assert_eq!(read(&working, vec![id], WhatAgain::Everything).await, 1);
    assert_eq!(unread(&working).await, [0; 0]);
    let first = stored(&importer, "archive", id, "pdf").unwrap();
    assert!(first.starts_with(b"%PDF"));
    let after = importer.document(&Actor::system(), id).await;
    assert_eq!(after.modified_at, scan.modified_at);
    assert_eq!(after.page_count, scan.page_count);
    let words = scan.content.split_whitespace();
    assert!(words.count() > 20, "{}", scan.content);
    let history = importer.test.history(id).await;
    let change = history.last().unwrap().changes();
    assert_eq!(change["archive_checksum"][0], "None");

    // The original does not change, and a new archive file takes the place of the old
    // one. For a moment, it has another name.
    let original = importer.original(id).await;
    assert_eq!(original.1, sample("scan-gray.pdf"));
    let place = importer.path(&format!("media/documents/archive/{id:07}.pdf"));
    fs::write(&place, "%PDF-something that nobody knows").unwrap();
    assert_eq!(read(&working, vec![id], WhatAgain::Everything).await, 1);
    let name = archive_file(&importer, id).await.unwrap();
    assert_eq!(name, format!("{id:07}_01.pdf"));
    let new = fs::read(place.with_file_name(&name)).unwrap();
    assert!(new.starts_with(b"%PDF-1"));
    // Nobody knows the file at the old place, so it stays.
    assert_eq!(
        fs::read(&place).unwrap(),
        b"%PDF-something that nobody knows"
    );
    fs::remove_file(&place).unwrap();
    Moves::new(working.imports.clone())
        .rename_all(|_, _| ())
        .await
        .unwrap();
    assert_eq!(stored(&importer, "archive", id, "pdf").unwrap(), new);
    // The last step is a new name for the archive file, and no change of the document.
    let after = importer.document(&Actor::system(), id).await;
    assert_eq!(after.modified_at, scan.modified_at);
    assert_eq!(read(&working, vec![id], WhatAgain::Everything).await, 1);
    let name = archive_file(&importer, id).await.unwrap();
    assert_eq!(importer.files("media/documents/archive"), [name]);
    assert!(notes(&importer).await.is_empty());
    working.stop().await;

    // Without archive files, the one that is there stays.
    importer.settings.processing.archive_files = ArchiveFiles::Never;
    let working = importer.start().await;
    let files = importer.files("media");
    assert_eq!(read(&working, vec![id], WhatAgain::Everything).await, 1);
    assert_eq!(read(&working, vec![id], WhatAgain::Thumbnail).await, 1);
    assert_eq!(importer.files("media"), files);
    assert_eq!(importer.files("scratch"), [""; 0]);
    working.stop().await;
}

/// Somebody has deleted a file by hand, and the start has seen it.
#[tokio::test(flavor = "multi_thread")]
async fn a_lost_archive_file_comes_back() {
    let importer = importer().await;
    let working = importer.start().await;
    let scan = import_document(&importer, &working, "scan.pdf", &sample("scan-gray.pdf")).await;
    let id = scan.id;
    fs::remove_file(importer.path(&format!("media/documents/archive/{id:07}.pdf"))).unwrap();
    let lost = "UPDATE depaper_document_files SET lost_files = 'archive,thumbnail'";
    importer.test.sql(lost).await;
    assert_eq!(archive_file(&importer, id).await, None);
    assert_eq!(unread(&working).await, [id]);
    // A thumbnail needs the archive file only if there is one.
    assert_eq!(read(&working, vec![id], WhatAgain::Thumbnail).await, 1);
    assert_eq!(unread(&working).await, [id]);
    assert_eq!(read(&working, vec![id], WhatAgain::Everything).await, 1);
    assert_eq!(unread(&working).await, [0; 0]);
    let system = Actor::system();
    let version = importer
        .test
        .archive
        .stored_version(&system, id, Some(id))
        .await
        .unwrap();
    assert!(matches!(
        version.thumbnail(),
        Location::At(Folder::Thumbnails, _)
    ));
    assert!(archive_file(&importer, id).await.is_some());
    working.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_old_program_keeps_its_archive_file() {
    let mut importer = importer().await;
    let working = importer.start().await;
    let scan = import_document(&importer, &working, "scan.pdf", &sample("scan-gray.pdf")).await;
    working.stop().await;
    let old = format!("{:07}.pdf", scan.id);
    let content = stored(&importer, "archive", scan.id, "pdf").unwrap();
    importer
        .test
        .sql("UPDATE depaper_installation SET takeover = 'finished'")
        .await;
    let named = (Folder::ArchiveFiles, old.clone());
    importer.settings.old_files = Some(OldFiles::new(move |files: Vec<FilePlace>| {
        let named = named.clone();
        async move { Ok(files.into_iter().filter(|file| *file == named).collect()) }
    }));
    let working = importer.start().await;
    for _ in 0..2 {
        assert_eq!(
            read(&working, vec![scan.id], WhatAgain::Everything).await,
            1
        );
        Moves::new(working.imports.clone())
            .rename_all(|_, _| ())
            .await
            .unwrap();
        assert_eq!(
            stored(&importer, "archive", scan.id, "pdf").as_ref(),
            Some(&content)
        );
        let files = importer.files("media/documents/archive");
        assert_eq!(files.len(), 2, "{files:?}");
        assert_ne!(archive_file(&importer, scan.id).await, Some(old.clone()));
    }
    assert_eq!(notes(&importer).await.len(), 1);
    working.stop().await;

    importer.settings.old_files = None;
    importer
        .test
        .sql("UPDATE depaper_installation SET takeover = 'none'")
        .await;
    let media = MediaStore::open(&importer.path("media")).unwrap();
    let archive = importer.test.archive.clone();
    Trash::new(archive, media, None, None).finish().await;
    assert_eq!(importer.files("media/documents/archive").len(), 1);
    assert!(notes(&importer).await.is_empty());
}

/// The whole life of a document beside an old installation. Each file belongs to
/// somebody at each moment, so in the end no file is left.
#[tokio::test(flavor = "multi_thread")]
async fn no_file_is_left_after_readings_and_new_titles() {
    let mut importer = importer().await;
    importer.settings.processing.archive_files = ArchiveFiles::Always;
    importer.settings.names = FileNames {
        template: Some("{{ title }}".into()),
        removes_missing: false,
    };
    let old = OldDatabase::default();
    old.names(&[]);
    importer.settings.old_files = Some(old.question());
    let working = importer.start().await;
    let system = Actor::system();
    let values = ImportValues {
        title: Some("Rent".into()),
        ..Default::default()
    };
    let content = pdf(&["Rent"], false);
    let task = upload(&working.imports, &system, "a.pdf", &content, values);
    let record = importer.end_of(&task.await.unwrap()).await;
    let id = record.result["document_id"].as_i64().unwrap();
    let test = &importer.test;
    test.sql("UPDATE depaper_installation SET takeover = 'finished'")
        .await;
    let of_the_old = [Folder::Originals, Folder::ArchiveFiles].map(|folder| (folder, "Rent.pdf"));
    old.names(&of_the_old);
    let kept = ["archive/Rent.pdf", "originals/Rent.pdf"];
    let content =
        || kept.map(|name| fs::read(importer.path("media/documents").join(name)).unwrap());
    let before = content();

    let moves = Moves::new(working.imports.clone());
    for title in ["Letter", "Bill"] {
        let document = test.archive.open::<Document>(&system, id).await.unwrap();
        let input = DocumentInput {
            title: Some(title.into()),
            ..Default::default()
        };
        let details = (DocumentDetails::default(), false);
        let sharing = SharingInput::default();
        let changed = document.change(&input, &sharing, details);
        changed.await.unwrap();
        moves.rename_all(|_, _| ()).await.unwrap();
        for _ in 0..2 {
            assert_eq!(read(&working, vec![id], WhatAgain::Everything).await, 1);
            moves.rename_all(|_, _| ()).await.unwrap();
        }
        let name = format!("{title}.pdf");
        assert_eq!(archive_file(&importer, id).await, Some(name.clone()));
        let files = importer.files("media/documents/archive");
        assert_eq!(
            files,
            BTreeSet::from([name, "Rent.pdf".into()])
                .into_iter()
                .collect::<Vec<_>>()
        );
        assert!(content() == before, "{title}");
    }
    working.stop().await;

    let media = MediaStore::open(&importer.path("media")).unwrap();
    let trash = Trash::new(test.archive.clone(), media, None, Some(old.question()));
    test.archive.move_to_trash(&system, id).await.unwrap();
    trash.empty(&system, Some(&[id])).await.unwrap();
    trash.finish().await;
    let documents = || {
        let mut files = importer.files("media/documents");
        files.retain(|name| !name.ends_with('/') && !name.contains(".depaper-archive"));
        files
    };
    assert_eq!(documents(), kept);
    assert!(content() == before);
    old.names(&[]);
    trash.finish().await;
    assert_eq!(documents(), [""; 0]);
    assert!(notes(&importer).await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_office_file_gets_its_pages_again() {
    let importer = importer().await;
    let working = importer.start().await;
    let letter = pack(&office::docx().parts);
    let document = import_document(&importer, &working, "letter.docx", &letter).await;
    assert!(has_archive_file(&document));
    let done = read(&working, vec![document.id], WhatAgain::Everything);
    assert_eq!(done.await, 1);
    let after = importer.document(&Actor::system(), document.id).await;
    assert_eq!(after.content, document.content);
    assert_eq!(after.page_count, document.page_count);
    let name = archive_file(&importer, document.id).await.unwrap();
    assert_eq!(importer.files("media/documents/archive"), [name]);
    // The words are the same, so only the archive file is in the history.
    let history = importer.test.history(document.id).await;
    let updates = history.iter().filter(|entry| entry.action == "update");
    for entry in updates {
        assert!(entry.changes().get("content").is_none(), "{entry:?}");
    }

    // Without its archive file, it has no other picture than new pages.
    let picture = || stored(&importer, "depaper-thumbnails", document.id, "webp");
    let before = picture().unwrap();
    let lost = "UPDATE depaper_document_files SET lost_files = 'archive'";
    importer.test.sql(lost).await;
    assert_eq!(archive_file(&importer, document.id).await, None);
    let done = read(&working, vec![document.id], WhatAgain::Thumbnail);
    assert_eq!(done.await, 1);
    assert!(picture().unwrap() == before, "it has another picture");
    assert_eq!(archive_file(&importer, document.id).await, None);
    working.stop().await;
}

/// The words on the first page of the archive file. A new one has another name.
async fn first_page(importer: &Importer, id: i64) -> String {
    let name = archive_file(importer, id).await.unwrap();
    let archive = importer.path("media/documents/archive").join(name);
    let page = ["-l", "1", archive.to_str().unwrap(), "-"];
    run("pdftotext", &page)
}

/// The setting for the pages of mails can have changed since the import.
#[tokio::test(flavor = "multi_thread")]
async fn a_mail_gets_the_pages_of_the_present_layout() {
    let mut importer = importer().await;
    let working = importer.start().await;
    let system = Actor::system();
    let tag = TagInput {
        label: named("Letters"),
        ..Default::default()
    };
    let tag = importer.test.create::<Tag>(tag).await.object.label.id;
    let values = ImportValues {
        title: Some("The order".into()),
        tags: vec![tag],
        ..Default::default()
    };
    let order = mail::order();
    let task = upload(&working.imports, &system, "order.eml", &order, values);
    let record = importer.end_of(&task.await.unwrap()).await;
    let id = record.result["document_id"].as_i64().unwrap();
    // Some programs leave this sign in a text.
    let nul = b"From: ada@example.test\r\nMIME-Version: 1.0\r\n\
        Content-Transfer-Encoding: base64\r\n\r\nVwBvAHIAZABzAA==\r\n";
    let other = import_document(&importer, &working, "nul.eml", nul).await;
    let before = importer.document(&system, id).await;
    let page = first_page(&importer, id).await;
    assert!(page.contains(mail::ONLY_PLAIN), "{page}");
    let picture = stored(&importer, "depaper-thumbnails", id, "webp").unwrap();
    working.stop().await;

    importer.settings.mail_layout = MailLayout::HtmlFirst;
    let working = importer.start().await;
    let done = read(&working, vec![id, other.id], WhatAgain::Everything);
    assert_eq!(done.await, 2);
    let page = first_page(&importer, id).await;
    assert!(
        page.contains(mail::ONLY_HTML) && !page.contains(mail::ONLY_PLAIN),
        "{page}"
    );
    assert!(stored(&importer, "depaper-thumbnails", id, "webp").unwrap() != picture);
    let after = importer.document(&system, id).await;
    assert_eq!(after.title, "The order");
    assert_eq!(after.tags, before.tags);
    assert_eq!(after.created, before.created);
    assert_eq!(after.modified_at, before.modified_at);
    assert_eq!(after.content, before.content);
    assert_eq!(after.page_count, before.page_count);
    let original = stored(&importer, "originals", id, "eml").unwrap();
    assert!(original == order, "it has another original");
    let other = importer.document(&system, other.id).await;
    assert!(other.content.ends_with("Words"), "{:?}", other.content);
    working.stop().await;
}

/// The storage path of a document decides where its new archive file is.
#[tokio::test(flavor = "multi_thread")]
async fn a_storage_path_names_the_new_archive_file() {
    let mut importer = importer().await;
    importer.settings.processing.archive_files = ArchiveFiles::Never;
    let working = importer.start().await;
    let shelf = StoragePathInput {
        label: named("Shelf"),
        path: Some("shelf/{{ title }}".into()),
    };
    let shelf = importer.test.create::<StoragePath>(shelf).await;
    let values = ImportValues {
        title: Some("Rent".into()),
        storage_path_id: Some(shelf.object.label.id),
        ..Default::default()
    };
    let (system, content) = (Actor::system(), pdf(&["Rent"], false));
    let task = upload(&working.imports, &system, "a.pdf", &content, values);
    let record = importer.end_of(&task.await.unwrap()).await;
    let id = record.result["document_id"].as_i64().unwrap();
    working.stop().await;
    let before = importer.document(&system, id).await;
    assert_eq!(
        importer.files("media/documents/originals"),
        ["shelf/Rent.pdf"]
    );

    importer.settings.processing.archive_files = ArchiveFiles::Always;
    let working = importer.start().await;
    // As in the server, the mover works beside the readings.
    let moves = Moves::new(working.imports.clone());
    let mover = tokio::spawn(async move { moves.run().await });
    let mut files = Vec::new();
    for _ in 0..3 {
        assert_eq!(read(&working, vec![id], WhatAgain::Everything).await, 1);
        let name = "shelf/Rent.pdf".to_owned();
        for _ in 0..200 {
            if archive_file(&importer, id).await == Some(name.clone()) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert_eq!(archive_file(&importer, id).await, Some(name.clone()));
        assert_eq!(importer.files("media/documents/archive"), [name]);
        files.push(
            importer
                .path("media/documents/archive/shelf/Rent.pdf")
                .metadata()
                .unwrap()
                .ino(),
        );
        assert_eq!(
            importer.document(&system, id).await.modified_at,
            before.modified_at
        );
    }
    files.dedup();
    assert_eq!(files.len(), 3, "a new reading makes a new file");
    assert_eq!(
        importer.files("media/documents/originals"),
        ["shelf/Rent.pdf"]
    );
    mover.abort();
    working.stop().await;
}

/// As an administrator runs it. Nobody else gives the files their names.
#[tokio::test(flavor = "multi_thread")]
async fn the_command_keeps_the_names_and_the_times() {
    let database = TestDatabase::create(System::Sqlite).await;
    let settings = database.settings.clone();
    let mut importer = with_engines(Importer::new(database).await);
    importer.settings.processing.archive_files = ArchiveFiles::Always;
    importer.settings.names = FileNames {
        template: Some("{{ title }}".into()),
        removes_missing: false,
    };
    let working = importer.start().await;
    let system = Actor::system();
    let mut before = Vec::new();
    for title in ["Letter", "Rent"] {
        let values = ImportValues {
            title: Some(title.into()),
            ..Default::default()
        };
        let content = pdf(&[title], false);
        let task = upload(&working.imports, &system, "a.pdf", &content, values);
        let record = importer.end_of(&task.await.unwrap()).await;
        let id = record.result["document_id"].as_i64().unwrap();
        before.push(importer.document(&system, id).await);
    }
    working.stop().await;
    for round in 0..3 {
        let output = program("document_archiver", &settings)
            .arg("--overwrite")
            .env("PAPERLESS_MEDIA_ROOT", importer.path("media"))
            .env("PAPERLESS_FILENAME_FORMAT", "{{ title }}")
            .env("PAPERLESS_ARCHIVE_FILE_GENERATION", "always")
            .env("DEPAPER_PDFIUM", programs().pdfium)
            .env("PATH", std::env::var_os("PATH").unwrap())
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{text}");
        assert!(text.contains("2 documents were read again"), "{text}");
        let files = importer.files("media/documents/archive");
        assert_eq!(files, ["Letter.pdf", "Rent.pdf"], "{round}");
        for document in &before {
            let after = importer.document(&system, document.id).await;
            assert_eq!(after.modified_at, document.modified_at, "{round}");
        }
        assert!(notes(&importer).await.is_empty());
    }
}

/// The administrator has corrected the settings.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_reading_uses_the_settings_of_today() {
    let mut importer = importer().await;
    importer.settings.processing.mode = Mode::Off;
    let working = importer.start().await;
    let scan = import_document(&importer, &working, "scan.pdf", &sample("scan-gray.pdf")).await;
    assert_eq!(scan.content.trim(), "");
    working.stop().await;

    let part = |content: &[u8], part: u8| {
        let words = format!("<pdfaid:part>{part}</pdfaid:part>").into_bytes();
        content.windows(words.len()).any(|window| window == words)
    };
    let mut texts = Vec::new();
    for (output, number) in [(Output::PdfA2, 2), (Output::PdfA3, 3)] {
        importer.settings.processing.mode = Mode::Auto;
        importer.settings.processing.output = output;
        let working = importer.start().await;
        assert_eq!(
            read(&working, vec![scan.id], WhatAgain::Everything).await,
            1
        );
        let name = archive_file(&importer, scan.id).await.unwrap();
        let place = importer.path("media/documents/archive").join(name);
        assert!(part(&fs::read(place).unwrap(), number), "{output:?}");
        texts.push(importer.document(&Actor::system(), scan.id).await.content);
        working.stop().await;
    }
    assert!(texts[0].split_whitespace().count() > 20, "{texts:?}");
    assert_eq!(texts[0], texts[1]);
}
