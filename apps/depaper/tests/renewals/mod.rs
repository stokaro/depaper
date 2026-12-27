//! Documents with an archive file that are read again. `read_again.rs` has the
//! tests that need no engine.

pub mod kills;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::process::Stdio;
use std::time::{Duration, Instant};

use depaper_core::{
    Actor, Document, DocumentDetails, DocumentInput, FileCheck, FileNames, FilePlace, ImportValues,
    Location, MailRuleInput, Moves, OldFiles, Renewals, SharingInput, StoragePath,
    StoragePathInput, StoredVersion, Tag, TagInput, Trash, Unread, WhatAgain,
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
use crate::mailroom::World;
use crate::page_edits::{pdf, run};
use crate::program::{Server, program};
use crate::{
    has_archive_file, import_document, importer, on_every_system, programs, sample, stored,
    with_engines,
};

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

/// The mail is stored as the server has it, and its pages are the ones that the mail
/// rule wants, also after a new reading.
#[tokio::test(flavor = "multi_thread")]
async fn a_whole_mail_keeps_the_pages_of_its_rule() {
    let database = TestDatabase::create(System::Sqlite).await;
    let world = World::with(database, |importer| importer.programs = programs()).await;
    let owner = world.test().user("anna", &[]).await.0;
    let rule = MailRuleInput {
        // The mail and its files, with the pages of the HTML only.
        consumption_scope: Some(3),
        pdf_layout: Some(3),
        assign_title_from: Some(2),
        assign_owner_from_rule: Some(false),
        ..MailRuleInput::default()
    };
    world.rule_of(Some(owner), "All", rule).await;
    let mut order = mail::order();
    let subject = "Subject: {{ title }}: a/b?\r\nX-Old-Subject:";
    let place = order
        .windows(8)
        .position(|part| part == b"Subject:")
        .unwrap();
    order.splice(place..place + 8, subject.bytes());
    world.server.put("INBOX", &order);
    // No text has these signs, but a mail server has said that it is a mail.
    let empty = b"From: ada@example.test\r\nDate: Fri, 01 Mar 2024 09:00:00 +0000\r\n\r\n\
        Words \x01\0\x02\r\n";
    world.server.put("INBOX", empty);
    world.fetch_all().await;

    let importer = &world.importer;
    let system = Actor::system();
    let mut mails = Vec::new();
    for id in importer.document_ids().await {
        let document = importer.document(&system, id).await;
        let name = document.versions[0].original_name.clone().unwrap();
        if name.ends_with(".eml") {
            mails.push((document.title, name, id));
        }
    }
    mails.sort();
    let names: Vec<_> = mails
        .iter()
        .map(|(title, name, _)| (&**title, &**name))
        .collect();
    let expected = [
        ("mail", "mail.eml"),
        ("{{ title }}: a/b?", "{{ title }} ab.eml"),
    ];
    assert_eq!(names, expected);
    let id = mails[1].2;
    let (_, original) = importer.original(id).await;
    assert!(original == order, "the mail has changed");
    let owners = world
        .tasks()
        .await
        .into_iter()
        .filter(|task| task.owner == Some(owner));
    assert_eq!(owners.count(), 2);

    let is_right = |page: &str| page.contains(mail::ONLY_HTML) && !page.contains(mail::ONLY_PLAIN);
    let page = first_page(importer, id).await;
    assert!(is_right(&page), "{page}");
    let working = importer.start().await;
    assert_eq!(read(&working, vec![id], WhatAgain::Everything).await, 1);
    let page = first_page(importer, id).await;
    assert!(is_right(&page), "{page}");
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

on_every_system! {
    /// The new archive file gets the name of the old one in four steps. The work ends
    /// after each of them here, as after a kill. In each case, a reader gets the new file,
    /// and the next run gives it the name.
    async fn the_name_comes_back_after_a_stop_in_each_step(database: TestDatabase) {
        const REMOVALS: &str = "depaper_unfinished_removals";
        const MOVES: &str = "depaper_unfinished_moves";
        const FILES: &str = "depaper_document_files";
        let mut importer = with_engines(Importer::new(database).await);
        importer.settings.processing.archive_files = ArchiveFiles::Always;
        let old_database = OldDatabase::default();
        old_database.names(&[]);
        importer.settings.old_files = Some(old_database.question());
        let mut working = importer.start().await;
        let system = Actor::system();
        let content = pdf(&["Rent"], false);
        let task = upload(&working.imports, &system, "a.pdf", &content, ImportValues::default());
        let record = importer.end_of(&task.await.unwrap()).await;
        let id = record.result["document_id"].as_i64().unwrap();
        // So a file that nobody knows is never sent.
        importer.test.sql("UPDATE depaper_installation SET takeover = 'finished'").await;
        // An import leaves a mark, so that the mover looks at the name once more.
        look_at_names(&working).await;
        assert_eq!(kills::moves(&importer).await, []);
        let before = names(&importer, id).await;
        let name = before.2.clone().unwrap();
        let media = MediaStore::open(&importer.path("media")).unwrap();
        let archive = importer.test.archive.clone();
        let version = async || archive.stored_version(&system, id, None).await.unwrap();
        let is_right = async |mut version: StoredVersion, step: &str| {
            let opened = archive.open_version(&system, &media, &mut version, Folder::ArchiveFiles);
            let opened = opened.await.unwrap();
            assert_ne!(opened.check, FileCheck::Other, "{step}");
            let (_, checksum) = media.read_identity(Folder::ArchiveFiles, &opened.path).unwrap();
            assert_eq!(Some(checksum), version.archive_checksum, "{step}");
        };
        let new_name = format!("NEW.archive_path = '{name}'");
        let of_document = format!("OLD.document_id = {id}");
        // Each reading makes another file. With the same settings, it would have the same
        // bytes, and nobody could see which one it is.
        let kinds = [Output::PdfA3, Output::PdfA2].into_iter().cycle();
        let steps = [
            ("the old file is gone", "INSERT", REMOVALS, r#"NEW.note LIKE '%"files":[],%"archive"%'"#),
            ("nobody has noted the move", "INSERT", MOVES, "NEW.note IS NOT NULL"),
            ("the file has both names", "UPDATE", FILES, &*new_name),
            ("the database has the name", "DELETE", MOVES, &*of_document),
        ];
        for ((step, change, table, rows), output) in steps.into_iter().zip(kinds) {
            working.stop().await;
            importer.settings.processing.output = output;
            working = importer.start().await;
            let old = version().await;
            importer.test.refuse(change, table, rows).await;
            assert_eq!(read(&working, vec![id], WhatAgain::Everything).await, 1, "{step}");
            importer.test.refuse_nothing(table).await;
            assert_ne!(version().await.archive_checksum, old.archive_checksum, "{step}");
            let left = (notes(&importer).await, kills::moves(&importer).await);
            assert!(!(left.0.is_empty() && left.1.is_empty()), "{step}");
            // Somebody has asked for the document before the reading or after it.
            is_right(old.clone(), step).await;
            is_right(version().await, step).await;

            Renewals::new(working.imports.clone()).finish().await;
            assert_eq!(names(&importer, id).await, before, "{step}");
            assert!(notes(&importer).await.is_empty(), "{step}");
            assert_eq!(kills::moves(&importer).await, [], "{step}");
            let files = importer.files("media/documents/archive");
            assert_eq!(files, std::slice::from_ref(&name), "{step}");
            is_right(old, step).await;
        }

        // Somebody has deleted the old file by hand. The new one gets its name all the same.
        let place = importer.path("media/documents/archive").join(&name);
        fs::remove_file(&place).unwrap();
        assert_eq!(read(&working, vec![id], WhatAgain::Everything).await, 1);
        assert_eq!(names(&importer, id).await, before);
        // Or another file is there. It stays, and the new one keeps its number.
        fs::write(&place, "%PDF-something that nobody knows").unwrap();
        assert_eq!(read(&working, vec![id], WhatAgain::Everything).await, 1);
        let (modified, original, archive) = names(&importer, id).await;
        assert_eq!((modified, original), (before.0, before.1.clone()));
        assert_ne!(archive, before.2);
        is_right(version().await, "another file").await;
        assert_eq!(fs::read(&place).unwrap(), b"%PDF-something that nobody knows");
        // When it is gone, the next look at the names gives the name back.
        fs::remove_file(&place).unwrap();
        look_at_names(&working).await;
        assert_eq!(names(&importer, id).await, before);
        working.stop().await;
    }
}

/// A document with the title `Old` that has its names, beside an old installation.
async fn beside_old_data() -> (Importer, Working, OldDatabase, i64) {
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
    let values = ImportValues {
        title: Some("Old".into()),
        ..Default::default()
    };
    let content = pdf(&["Rent"], false);
    let system = Actor::system();
    let task = upload(&working.imports, &system, "a.pdf", &content, values);
    let record = importer.end_of(&task.await.unwrap()).await;
    let id = record.result["document_id"].as_i64().unwrap();
    let finished = "UPDATE depaper_installation SET takeover = 'finished'";
    importer.test.sql(finished).await;
    look_at_names(&working).await;
    (importer, working, old, id)
}

async fn look_at_names(working: &Working) {
    let moves = Moves::new(working.imports.clone());
    moves.rename_all(|_, _| ()).await.unwrap();
}

/// Somebody corrects the title while the new archive file waits for the old name. The
/// file gets the name of the new title then, and never the old one again.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_title_counts_more_than_the_old_name() {
    let (importer, working, old, id) = beside_old_data().await;
    let system = Actor::system();
    let retitle = async |title: &str| {
        let archive = &importer.test.archive;
        let document = archive.open::<Document>(&system, id).await.unwrap();
        let input = DocumentInput {
            title: Some(title.into()),
            ..Default::default()
        };
        let details = (DocumentDetails::default(), false);
        let sharing = SharingInput::default();
        let changed = document.change(&input, &sharing, details);
        changed.await.unwrap();
        look_at_names(&working).await;
        assert_eq!(
            archive_file(&importer, id).await.unwrap(),
            format!("{title}.pdf")
        );
    };

    // The reading was killed after the old file was gone.
    let moves = "depaper_unfinished_moves";
    importer
        .test
        .refuse("INSERT", moves, "NEW.note IS NOT NULL")
        .await;
    assert_eq!(read(&working, vec![id], WhatAgain::Everything).await, 1);
    importer.test.refuse_nothing(moves).await;
    retitle("New").await;
    Renewals::new(working.imports.clone()).finish().await;
    assert_eq!(archive_file(&importer, id).await.unwrap(), "New.pdf");

    // The old database still needs the old file, and is gone at the next reading.
    old.names(&[(Folder::ArchiveFiles, "New.pdf")]);
    assert_eq!(read(&working, vec![id], WhatAgain::Everything).await, 1);
    retitle("Newer").await;
    old.names(&[]);
    assert_eq!(read(&working, vec![id], WhatAgain::Everything).await, 1);
    assert_eq!(archive_file(&importer, id).await.unwrap(), "Newer.pdf");
    assert_eq!(importer.files("media/documents/archive"), ["Newer.pdf"]);
    assert!(notes(&importer).await.is_empty());
    working.stop().await;
}

/// The old installation needs the first archive file, and the document is read twice.
/// Then the old data goes, and the file loses its number.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_loses_its_number_with_the_old_data() {
    let (importer, working, old, id) = beside_old_data().await;
    let start = async || {
        let media = MediaStore::open(&importer.path("media")).unwrap();
        let archive = importer.test.archive.clone();
        Trash::new(archive, media, None, Some(old.question()))
            .finish()
            .await;
    };
    old.names(&[(Folder::ArchiveFiles, "Old.pdf")]);
    assert_eq!(read(&working, vec![id], WhatAgain::Everything).await, 1);

    // The second reading is killed. The server ends it, although the first file waits.
    let identities = "depaper_file_identities";
    importer
        .test
        .refuse("INSERT", identities, "NEW.thumbnail IS NOT NULL")
        .await;
    assert_eq!(read(&working, vec![id], WhatAgain::Everything).await, 1);
    importer.test.refuse_nothing(identities).await;
    assert_eq!(importer.files("media/documents/archive").len(), 3);
    Renewals::new(working.imports.clone()).finish().await;
    look_at_names(&working).await;
    let files = importer.files("media/documents/archive");
    assert_eq!(files, ["Old.pdf", "Old_01.pdf"]);

    // The server stops after the first file is gone: before its note is, or before
    // somebody knows that the name is free.
    old.names(&[]);
    let removals = "depaper_unfinished_removals";
    for (change, table, rows) in [
        ("DELETE", removals, "OLD.note IS NOT NULL"),
        ("INSERT", "depaper_unfinished_moves", "NEW.mark IS NOT NULL"),
    ] {
        importer.test.refuse(change, table, rows).await;
        start().await;
        importer.test.refuse_nothing(table).await;
        assert_eq!(importer.files("media/documents/archive"), ["Old_01.pdf"]);
        assert!(!notes(&importer).await.is_empty(), "{table}");
    }
    start().await;
    // `look_at_names` looks at all documents, and a server only at those with a mark.
    assert_eq!(kills::moves(&importer).await.len(), 1);
    look_at_names(&working).await;
    assert_eq!(importer.files("media/documents/archive"), ["Old.pdf"]);
    assert_eq!(archive_file(&importer, id).await.unwrap(), "Old.pdf");
    assert!(notes(&importer).await.is_empty());
    working.stop().await;
}

/// The time of the last change, the name of the original and the one of the archive
/// file.
async fn names(importer: &Importer, id: i64) -> (i64, String, Option<String>) {
    let system = Actor::system();
    let version = importer.test.archive.stored_version(&system, id, None);
    let version = version.await.unwrap();
    (
        version.modified_at,
        version.shown_original(),
        version.shown_archive(),
    )
}

/// The commands as an administrator runs them, beside a server. Documents with the same
/// title have numbers behind the names of their files, and keep them.
#[tokio::test(flavor = "multi_thread")]
async fn commands_beside_a_server_keep_names_and_times() {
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
    let mut before = BTreeMap::new();
    for title in ["Same", "Rent", "Same", "Same", "Same", "Same", "Same"] {
        let values = ImportValues {
            title: Some(title.into()),
            ..Default::default()
        };
        let content = pdf(&[&format!("{title}{}", before.len())], false);
        let task = upload(&working.imports, &system, "a.pdf", &content, values);
        let record = importer.end_of(&task.await.unwrap()).await;
        let id = record.result["document_id"].as_i64().unwrap();
        before.insert(id, names(&importer, id).await);
    }
    working.stop().await;
    let now = async || {
        let mut now = BTreeMap::new();
        for id in before.keys() {
            now.insert(*id, names(&importer, *id).await);
        }
        now
    };
    let command = |name| {
        let mut command = program(name, &settings);
        command
            .env("PAPERLESS_MEDIA_ROOT", importer.path("media"))
            .env("PAPERLESS_FILENAME_FORMAT", "{{ title }}")
            .env("PAPERLESS_ARCHIVE_FILE_GENERATION", "always")
            .env("PAPERLESS_CONSUMPTION_DIR", importer.path("consume"))
            .env("DEPAPER_PDFIUM", programs().pdfium)
            .env("PATH", std::env::var_os("PATH").unwrap());
        command
    };
    // The server imports these while the commands work.
    let more = std::cell::Cell::new(0);
    let import_more = || {
        for _ in 0..4 {
            more.set(more.get() + 1);
            let name = format!("more-{}.pdf", more.get());
            fs::write(importer.path("consume").join(&name), pdf(&[&name], false)).unwrap();
        }
    };
    let read_all = || {
        let mut command = command("document_archiver");
        command.args(["--overwrite", "--processes", "2"]);
        command.stdout(Stdio::null()).stderr(Stdio::piped());
        command.spawn().unwrap()
    };
    let mut server = Server::run(&mut command("serve"));
    server.wait_for("listening on ");
    for round in 0..3 {
        import_more();
        for running in [read_all(), read_all(), read_all()] {
            let output = running.wait_with_output().unwrap();
            let text = String::from_utf8_lossy(&output.stderr);
            assert!(output.status.success(), "{text}");
            assert!(text.contains(" documents were read again"), "{text}");
            assert!(!text.contains(" ERROR "), "{text}");
        }
        assert_eq!(now().await, before, "{round}");
    }

    // The server ends what they leave when somebody kills them.
    for round in 0..3 {
        import_more();
        let mut running = [read_all(), read_all(), read_all()];
        let moment = 500 + uuid::Uuid::new_v4().as_u128() % 2500;
        tokio::time::sleep(Duration::from_millis(moment as u64)).await;
        for command in &mut running {
            command.kill().unwrap();
            command.wait().unwrap();
        }
        let begin = Instant::now();
        while !(notes(&importer).await.is_empty() && kills::moves(&importer).await.is_empty()) {
            assert!(begin.elapsed() < Duration::from_mins(1), "{round}");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        assert_eq!(now().await, before, "{round}");
    }

    // Each document has one archive file in the end, also the new ones. A command that
    // dies can leave a file that it was just writing. The next start removes it.
    let expected = before.len() + more.get();
    let is_tidy = async |also_unfinished: bool| {
        let mut files = importer.files("media/documents/archive");
        files.retain(|name| also_unfinished || !name.starts_with(".depaper-tmp-"));
        let open = (notes(&importer).await, kills::moves(&importer).await);
        let is_done = open.0.is_empty() && open.1.is_empty();
        let waiting = importer.files("consume");
        let state = format!("{expected}, {files:?}, {waiting:?}, {open:?}");
        (
            files.len() == expected && is_done && waiting.is_empty(),
            state,
        )
    };
    let becomes_tidy = async |also_unfinished: bool| {
        let begin = Instant::now();
        loop {
            let (is_tidy, state) = is_tidy(also_unfinished).await;
            if is_tidy {
                break;
            }
            assert!(begin.elapsed() < Duration::from_mins(1), "{state}");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    };
    becomes_tidy(false).await;
    server.signal("-TERM");
    assert!(server.wait_for_end().success());
    let server = Server::run(&mut command("serve"));
    server.wait_for("listening on ");
    becomes_tidy(true).await;
    assert_eq!(now().await, before);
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
