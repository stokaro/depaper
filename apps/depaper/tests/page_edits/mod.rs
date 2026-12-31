//! Changes of the pages of PDF files, from the request to the end of the last
//! import. qpdf does the work, so these tests are among the ones with engines.

pub mod kills;
mod moves;
mod served;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

use depaper_core::{
    Actor, Document, DocumentSelection, Error, FilePassword, ImportValues, Merge, PageChoice,
    PageEdit, PageOutput, PageRequest, SourceMode, Trigger, VersionMerge,
};
use depaper_database::System;
use serde_json::{Value, json};

use crate::common::{Test, TestDatabase, grants, holders, random_password};
use crate::importer::{Importer, Record, Working};
use crate::{log_of, on_every_system, with_engines};

const EVERYTHING: [&str; 5] = [
    "add_document",
    "view_document",
    "change_document",
    "delete_document",
    "view_tag",
];

const AS_VERSION: PageOutput = PageOutput {
    is_version: true,
    has_metadata: true,
    deletes_original: false,
};
const AS_DOCUMENT: PageOutput = PageOutput {
    is_version: false,
    has_metadata: true,
    deletes_original: false,
};
const IN_PLACE_OF_THE_OLD: PageOutput = PageOutput {
    is_version: false,
    has_metadata: true,
    deletes_original: true,
};

/// A PDF with one line on each page. The first word of the line tells the pages
/// apart, also in another file. With bookmarks, each page has one.
pub fn pdf(words: &[&str], has_bookmarks: bool) -> Vec<u8> {
    // The catalog, the tree, the font, the bookmarks, and three for each page.
    let page = |index: usize| 5 + 3 * index;
    let count = words.len();
    let kids: Vec<_> = (0..count)
        .map(|index| format!("{} 0 R", page(index)))
        .collect();
    let bookmarks = if has_bookmarks { "/Outlines 4 0 R" } else { "" };
    let last = page(count - 1) + 2;
    let mut objects = vec![
        format!("<</Type/Catalog/Pages 2 0 R{bookmarks}>>"),
        format!("<</Type/Pages/Kids[{}]/Count {count}>>", kids.join(" ")),
        "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".to_owned(),
        format!("<</Type/Outlines/First 7 0 R/Last {last} 0 R/Count {count}>>"),
    ];
    for (index, word) in words.iter().enumerate() {
        let number = page(index);
        objects.push(format!(
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 400 200]/Contents {} 0 R\
             /Resources<</Font<</F 3 0 R>>>>>>",
            number + 1
        ));
        // A few letters are not a text.
        let line = format!("{word} is open on every second Friday of the month");
        let content = format!("BT /F 14 Tf 20 100 Td ({line}) Tj ET");
        let length = content.len();
        objects.push(format!("<</Length {length}>>stream\n{content}\nendstream"));
        let mut entry = format!("<</Title({word})/Parent 4 0 R/Dest[{number} 0 R/Fit]");
        if index > 0 {
            entry += &format!("/Prev {} 0 R", number - 1);
        }
        if index + 1 < count {
            entry += &format!("/Next {} 0 R", number + 5);
        }
        objects.push(entry + ">>");
    }
    let mut file = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for (index, object) in objects.iter().enumerate() {
        table += &format!("{:010} 00000 n \n", file.len());
        file.extend(format!("{} 0 obj\n{object}\nendobj\n", index + 1).bytes());
    }
    let start = file.len();
    file.extend(table.bytes());
    let size = objects.len() + 1;
    let end = format!("trailer\n<</Size {size}/Root 1 0 R>>\nstartxref\n{start}\n%%EOF\n");
    file.extend(end.bytes());
    file
}

pub fn run(program: &str, arguments: &[&str]) -> String {
    let output = Command::new(program).args(arguments).output().unwrap();
    let messages = String::from_utf8_lossy(&output.stderr);
    // The arguments can contain a password.
    assert!(output.status.success(), "{program}: {messages}");
    String::from_utf8(output.stdout).unwrap()
}

/// The first word of each page, and how far the page is turned. Poppler reads
/// the file, because qpdf made it.
pub fn pages(folder: &Path, content: &[u8]) -> Vec<(String, i32)> {
    let file = tempfile::NamedTempFile::new_in(folder).unwrap();
    fs::write(file.path(), content).unwrap();
    let path = file.path().to_str().unwrap();
    let text = run("pdftotext", &[path, "-"]);
    let words = text
        .split('\u{c}')
        .filter_map(|page| page.split_whitespace().next());
    let facts = run("pdfinfo", &["-l", "-1", path]);
    let turns = facts.lines().filter_map(|line| {
        let mut parts = line.split_whitespace();
        let is_turn = parts.next() == Some("Page") && parts.nth(1) == Some("rot:");
        is_turn.then(|| parts.next().unwrap().parse().unwrap())
    });
    words.map(ToOwned::to_owned).zip(turns).collect()
}

fn upright(words: &[&str]) -> Vec<(String, i32)> {
    words.iter().map(|word| ((*word).to_owned(), 0)).collect()
}

fn choice(page: u32, turn: i32) -> PageChoice {
    PageChoice { page, turn }
}

/// Something that the database does before a new row with this value.
fn when_added(system: System, row: (&str, &str, &str), statement: &str) -> String {
    let (table, column, value) = row;
    let name = format!("at_{column}_{value}");
    before_insert(
        system,
        &name,
        table,
        &format!("NEW.{column} = '{value}'"),
        statement,
    )
}

fn before_insert(
    system: System,
    name: &str,
    table: &str,
    is_this: &str,
    statement: &str,
) -> String {
    let trigger = format!("CREATE TRIGGER {name} BEFORE INSERT ON {table} FOR EACH ROW");
    match system {
        System::Sqlite => format!("{trigger} WHEN {is_this} BEGIN {statement}; END"),
        System::Postgres => format!(
            "CREATE FUNCTION {name}() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER AS \
             $$ BEGIN {statement}; RETURN NEW; END $$; \
             {trigger} WHEN ({is_this}) EXECUTE FUNCTION {name}()"
        ),
        System::MariaDb => format!("{trigger} IF {is_this} THEN {statement}; END IF"),
    }
}

fn when_titled(system: System, title: &str, statement: &str) -> String {
    when_added(system, ("depaper_documents", "title", title), statement)
}

/// An archive with its queue, and a user with all rights.
struct World {
    importer: Importer,
    working: Working,
    actor: Actor,
    user: i64,
}

impl World {
    async fn new(database: TestDatabase) -> Self {
        Self::of(with_engines(Importer::new(database).await)).await
    }

    async fn of(importer: Importer) -> Self {
        let (user, _) = importer.test.user("ada", &EVERYTHING).await;
        let actor = importer.test.actor(user).await;
        let working = importer.start().await;
        Self {
            importer,
            working,
            actor,
            user,
        }
    }

    fn test(&self) -> &Test {
        &self.importer.test
    }

    async fn upload_with(&self, name: &str, content: &[u8], values: ImportValues) -> i64 {
        let values = ImportValues {
            owner_id: Some(self.user),
            ..values
        };
        let task = self.working.upload(&self.actor, name, content, values);
        self.number_of(&task.await.unwrap()).await
    }

    async fn upload(&self, name: &str, words: &[&str]) -> i64 {
        let values = ImportValues::default();
        self.upload_with(name, &pdf(words, false), values).await
    }

    async fn number_of(&self, task: &str) -> i64 {
        let record = self.importer.end_of(task).await;
        assert_eq!(record.status, "success", "{record:?}");
        record.result["document_id"].as_i64().unwrap()
    }

    async fn start(&self, actor: &Actor, ids: &[i64], edit: PageEdit) -> Result<String, Error> {
        let request = PageRequest {
            edit,
            mode: SourceMode::LatestVersion,
            trigger: Trigger::ApiUpload,
        };
        let selection = DocumentSelection::Ids(ids.into());
        let imports = &self.working.imports;
        imports.start_page_edit(actor, &selection, &request).await
    }

    /// Waits for the operation and for all its imports. Returns the record of
    /// the operation, and the numbers of the new files.
    async fn edit(&self, documents: &[i64], edit: PageEdit) -> (Record, Vec<i64>) {
        let before = self.importer.records().await.len();
        let task = self.start(&self.actor, documents, edit).await.unwrap();
        self.results(before, &task).await
    }

    async fn results(&self, before: usize, task: &str) -> (Record, Vec<i64>) {
        self.importer.end_of(task).await;
        let imports = self.importer.records().await.split_off(before + 1);
        let mut files = Vec::new();
        for (import, _) in imports {
            files.push(self.number_of(&import).await);
        }
        (self.importer.record(task).await, files)
    }

    async fn document(&self, id: i64) -> Document {
        self.importer.document(&Actor::system(), id).await
    }

    /// The pages of a stored original.
    async fn pages(&self, file: i64) -> Vec<(String, i32)> {
        let (_, content) = self.importer.original(file).await;
        pages(self.importer.folder.path(), &content)
    }

    /// What the last imports say about old documents that stay.
    async fn kept(&self, imports: usize) -> Vec<Value> {
        let records = self.importer.records().await;
        let last = records.iter().rev().take(imports);
        let kept = last.filter_map(|(_, record)| record.result.get("originals_kept"));
        kept.cloned().collect()
    }

    /// An operation that keeps the old documents, because all of them but `other`
    /// have another version. Returns the numbers of the new files.
    async fn edit_and_keep(
        &self,
        documents: &[i64],
        edit: PageEdit,
        imports: usize,
        other: i64,
    ) -> Vec<i64> {
        let (record, new) = self.edit(documents, edit).await;
        assert_eq!((record.status.as_str(), new.len()), ("success", imports));
        let reason = |id| {
            if id == other {
                "other_document"
            } else {
                "other_version"
            }
        };
        let kept = documents.iter().map(|&id| (id, reason(id).to_owned()));
        let reported = self.kept(imports).await;
        assert_eq!(reported.len(), 1);
        let reported = reported[0].as_array().unwrap().iter().map(|kept| {
            let reason = kept["reason"].as_str().unwrap().to_owned();
            (kept["document_id"].as_i64().unwrap(), reason)
        });
        assert_eq!(reported.collect::<BTreeMap<_, _>>(), kept.collect());
        for id in documents {
            assert!(!self.is_in_trash(*id).await);
        }
        new
    }

    async fn is_in_trash(&self, id: i64) -> bool {
        !self.importer.document_ids().await.contains(&id)
    }

    /// No operation leaves a file that nobody knows.
    async fn stop(self) {
        self.working.stop().await;
        assert!(self.importer.is_tidy().await);
        assert_eq!(self.importer.files("data"), [""; 0]);
        assert_eq!(self.importer.files("scratch"), [""; 0]);
    }
}

fn is_success(record: &Record, operation: &str, documents: usize) {
    assert_eq!(record.status, "success", "{record:?}");
    assert_eq!(record.result["operation"], operation);
    assert_eq!(record.result["document_count"], documents);
    // Nothing is left to do.
    assert_eq!(record.private_input, None);
}

on_every_system! {
    async fn a_turn_names_the_file_that_failed(database: TestDatabase) {
        let world = World::new(database).await;
        let a = world.upload("a.pdf", &["Boathouse"]).await;
        let b = world.upload("b.pdf", &["Sandwiches"]).await;
        let c = world.upload("c.pdf", &["Storeroom"]).await;
        let (name, _) = world.importer.original(b).await;
        let path = world.importer.path("media/documents/originals").join(name);
        fs::write(path, b"%PDF-1.7\ntruncated").unwrap();

        let mut sender = crate::common::live::browser(world.test(), world.user).await;
        let mut other = crate::common::live::superuser(world.test()).await;
        let (record, new) = world.edit(&[a, b, c], PageEdit::Turn { degrees: 90 }).await;
        assert_eq!(record.status, "failure", "{record:?}");
        let reason = format!("{b} (the file is damaged)");
        let start = "Only a part of the documents was changed.";
        assert_eq!(record.message(), format!("{start} Depaper could not do this for: {reason}."));
        assert_eq!(record.result["failed"], json!([{ "document_id": b, "reason": "damaged" }]));
        let pages = |messages: Vec<depaper_core::LiveMessage>| {
            messages.into_iter().find_map(|message| match message {
                depaper_core::LiveMessage::BulkOperation(operation) => operation.page_failures,
                _ => None,
            })
        };
        let live = pages(sender.heard(world.test()).await).unwrap();
        assert!(live.partial);
        assert_eq!(live.more, 0);
        assert_eq!(json!(live.failed), record.result["failed"]);
        assert!(pages(other.heard(world.test()).await).is_none());
        assert_eq!(new.len(), 2);
        for (id, word) in [(a, "Boathouse"), (c, "Storeroom")] {
            let document = world.document(id).await;
            assert_eq!(document.versions.len(), 2);
            assert_eq!(world.pages(document.current_file_id).await, [(word.to_owned(), 90)]);
        }
        assert_eq!(world.document(b).await.versions.len(), 1);
        world.stop().await;
    }

    async fn a_turn_makes_a_version_and_a_turn_back_another(database: TestDatabase) {
        let world = World::new(database).await;
        let words = ["Boathouse", "Sandwiches"];
        let turned = |degrees| words.map(|word| (word.to_owned(), degrees)).to_vec();
        let id = world.upload("a.pdf", &words).await;
        let text = world.upload_with("a.txt", b"Only a text", ImportValues::default()).await;
        let first = world.importer.original(id).await;

        let (record, new) = world.edit(&[id, text], PageEdit::Turn { degrees: 90 }).await;
        is_success(&record, "rotate", 2);
        assert_eq!(record.result["failed"], json!([]));
        let left_out = json!([{ "document_id": text, "reason": "not_a_pdf" }]);
        assert_eq!(record.result["left_out"], left_out);
        assert_eq!(new.len(), 1);
        assert_eq!(world.pages(new[0]).await, turned(90));
        // The next operation reads the newest file.
        let (_, back) = world.edit(&[id], PageEdit::Turn { degrees: -90 }).await;
        assert_eq!(world.pages(back[0]).await, turned(0));

        let document = world.document(id).await;
        let versions: Vec<_> = document.versions.iter().map(|version| version.id).collect();
        assert_eq!(versions, [back[0], new[0], id]);
        assert_eq!(document.current_file_id, back[0]);
        let name = document.versions[0].original_name.clone();
        assert_eq!(name, Some(format!("{id}_rotated.pdf")));
        assert_eq!(world.importer.original(id).await, first);
        assert_eq!(world.document(text).await.versions.len(), 1);

        // Nothing to do is a success too.
        let (record, new) = world.edit(&[id], PageEdit::Turn { degrees: 360 }).await;
        is_success(&record, "rotate", 1);
        assert_eq!((new.len(), world.document(id).await.versions.len()), (0, 3));
        world.stop().await;
    }

    async fn a_page_edit_cannot_replace_the_version_added_while_it_worked(database: TestDatabase) {
        let world = World::new(database).await;
        let id = world.upload("a.pdf", &["First", "Second"]).await;
        let (_, new) = world.edit(&[id], PageEdit::Turn { degrees: 90 }).await;
        let newest = new[0];
        let set_current = |file| {
            format!("UPDATE depaper_documents SET current_file_id = {file} WHERE id = {id}")
        };
        let system = world.test().database.system();
        // Change the current version after the import's initial check, when
        // it writes the note about the files it is about to store.
        let change = before_insert(
            system,
            "at_import_note",
            "depaper_unfinished_imports",
            r#"NEW.note NOT LIKE '%"unneeded"%'"#,
            &set_current(newest),
        );
        world.test().sql(&change).await;
        let media = world.importer.files("media");
        let choose = PageEdit::Choose {
            results: vec![vec![choice(2, 0)]],
            output: AS_VERSION,
        };
        let mut kept = Vec::new();
        for edit in [PageEdit::Turn { degrees: 180 }, choose] {
            world.test().sql(&set_current(id)).await;
            let before = world.importer.records().await.len();
            let task = world.start(&world.actor, &[id], edit).await.unwrap();
            world.importer.end_of(&task).await;
            let records = world.importer.records().await;
            let (import, _) = &records[before + 1];
            let failed = world.importer.end_of(import).await;
            assert_eq!(failed.status, "failure", "{failed:?}");
            assert!(failed.message().contains("changed while its pages were being edited"));
            kept.push(world.importer.kept_file(&failed));
            let document = world.document(id).await;
            assert_eq!(document.current_file_id, newest);
            assert_eq!(document.versions.len(), 2);
        }
        world.working.stop().await;
        assert!(world.importer.is_tidy().await);
        let data = world.importer.path("data");
        let files = world.importer.files("data");
        let files: Vec<_> = files.iter().map(|name| data.join(name)).collect();
        kept.sort();
        assert_eq!(files, kept);
        assert!(world.importer.files("scratch").is_empty());
        assert_eq!(world.importer.files("media"), media);
    }

    async fn chosen_pages_become_a_version(database: TestDatabase) {
        let world = World::new(database).await;
        let words = ["Boathouse", "Sandwiches", "Storeroom"];
        let id = world.upload("a.pdf", &words).await;
        let edit = |pages: &[PageChoice]| PageEdit::Choose {
            results: vec![pages.into()],
            output: AS_VERSION,
        };
        let (record, new) = world.edit(&[id], edit(&[choice(3, 0), choice(1, 90)])).await;
        is_success(&record, "edit_pdf", 1);
        let expected = [("Storeroom".to_owned(), 0), ("Boathouse".to_owned(), 90)];
        assert_eq!(world.pages(new[0]).await, expected);
        assert_eq!(world.pages(id).await, upright(&words));
        let document = world.document(id).await;
        assert_eq!((document.current_file_id, document.page_count), (new[0], Some(2)));

        // The newest file has two pages now, and the first one still has three.
        let refused = world.start(&world.actor, &[id], edit(&[choice(3, 0)])).await;
        assert!(matches!(refused, Err(Error::Invalid(_))), "{refused:?}");
        let request = PageRequest {
            edit: edit(&[choice(3, 0)]),
            mode: SourceMode::ExplicitSelection,
            trigger: Trigger::ApiUpload,
        };
        let before = world.importer.records().await.len();
        let (imports, selection) = (&world.working.imports, DocumentSelection::Ids(vec![id]));
        let task = imports.start_page_edit(&world.actor, &selection, &request).await;
        let (_, new) = world.results(before, &task.unwrap()).await;
        assert_eq!(world.pages(new[0]).await, upright(&["Storeroom"]));
        world.stop().await;
    }

    async fn a_stack_number_from_a_new_reading_is_not_a_page_transfer(database: TestDatabase) {
        let world=World::new(database).await;
        let [_,_,_,_,sample,_,_] = depaper_test_documents::barcodes::samples();
        let id=world.upload_with(sample.name,&sample.content,ImportValues::default()).await;
        assert_eq!(world.document(id).await.archive_serial_number,None);
        crate::barcodes::save(&world.working,"barcode_enable_asn",json!(true)).await;
        let split=PageEdit::Split {parts:vec![(1,1),(2,2)],deletes_originals:true};
        let ids=[id];
        let edit=world.edit(&ids,split);
        let (done,parts)=tokio::time::timeout(std::time::Duration::from_secs(15), edit).await.unwrap();
        is_success(&done,"split",1);
        assert_eq!(world.document(parts[0]).await.archive_serial_number,Some(123));
        assert_eq!(world.document(parts[1]).await.archive_serial_number,None);
        assert!(world.is_in_trash(id).await);
        world.stop().await;
    }

    async fn legacy_splits_copy_grants_and_page_removal_preserves_the_original(database: TestDatabase) {
        let world = World::new(database).await;
        let test = world.test();
        let tag = test.tag("Rent", None).await;
        let (reader, _) = test.user("ben", &["view_document"]).await;
        let ben = test.actor(reader).await;
        let words = ["Boathouse", "Sandwiches", "Storeroom", "Gate"];
        let values = ImportValues {
            title: Some("Boats".into()),
            tags: vec![tag],
            grants: grants(holders(&[reader], &[]), holders(&[], &[])),
            ..Default::default()
        };
        let id = world.upload_with("main.pdf", &pdf(&words, false), values).await;
        let split = PageEdit::Split { parts: vec![(1,1),(2,4)], deletes_originals: true };
        let (record, parts) = world.edit(&[id],split).await;
        is_success(&record, "split", 1);
        assert_eq!(parts.len(),2);
        assert!(world.is_in_trash(id).await);
        assert_eq!(world.pages(id).await, upright(&words));
        for (index,&part) in parts.iter().enumerate() {
            let seen = world.importer.document(&ben, part).await;
            assert_eq!(seen.title, format!("Boats (split {})", index+1));
            assert_eq!(world.document(part).await.tags, vec![tag]);
        }
        let part = parts[1];
        let (record, files) = world.edit(&[parts[0]], PageEdit::DeletePages { pages: vec![1] }).await;
        assert_eq!(record.status,"failure");
        assert!(record.message().contains("no pages would remain"), "{record:?}");
        assert!(files.is_empty());
        assert_eq!(world.document(parts[0]).await.versions.len(),1);
        let (record, files) = world.edit(&[part],PageEdit::DeletePages { pages: vec![9] }).await;
        assert_eq!(record.status,"failure");
        assert!(files.is_empty());
        let (record, files) = world.edit(&[part],PageEdit::DeletePages { pages: Vec::new() }).await;
        is_success(&record,"delete_pages",1);
        assert!(files.is_empty());
        let (record, files) = world.edit(&[part],PageEdit::DeletePages { pages: vec![2,2] }).await;
        is_success(&record,"delete_pages",1);
        assert_eq!(files.len(),1);
        assert_eq!(world.pages(files[0]).await, upright(&["Sandwiches","Gate"]));
        assert_eq!(world.pages(part).await, upright(&words[1..]));
        world.stop().await;
    }

    async fn legacy_page_removal_needs_owner_rights_until_the_import_commits(database: TestDatabase) {
        let world = World::new(database).await;
        let test = world.test();
        let (user, _) = test.user("ben", &EVERYTHING).await;
        let ben = test.actor(user).await;
        let shared = ImportValues {
            grants: grants(holders(&[user], &[]), holders(&[user], &[])),
            ..Default::default()
        };
        let id = world.upload_with("main.pdf", &pdf(&["Lake", "Gate"], false), shared).await;
        let owner = |who| format!("UPDATE depaper_documents SET owner_id = {who} WHERE id = {id}");
        test.sql(&owner(user)).await;
        // Transfer ownership at the note about the new files, after the
        // initial checks. Ben keeps the shared right to edit the document.
        let change = before_insert(
            test.database.system(),
            "at_import_note",
            "depaper_unfinished_imports",
            r#"NEW.note NOT LIKE '%"unneeded"%'"#,
            &owner(world.user),
        );
        test.sql(&change).await;
        let before = world.importer.records().await.len();
        let edit = PageEdit::DeletePages { pages: vec![1] };
        let task = world.start(&ben, &[id], edit).await.unwrap();
        world.importer.end_of(&task).await;
        let records = world.importer.records().await;
        let (import, _) = &records[before + 1];
        let result = world.importer.end_of(import).await;
        assert_eq!(result.status, "failure", "{result:?}");
        let kept = world.importer.document(&ben,id).await;
        let edit = PageEdit::DeletePages { pages: vec![1] };
        assert!(matches!(world.start(&ben, &[id], edit).await, Err(Error::Forbidden(_))));
        assert_eq!(kept.versions.len(),1);
        assert_eq!(world.pages(id).await, upright(&["Lake","Gate"]));
        world.working.stop().await;
    }

    async fn a_document_becomes_two_with_the_same_values(database: TestDatabase) {
        let world = World::new(database).await;
        let test = world.test();
        let tag = test.tag("Rent", None).await;
        let (reader, _) = test.user("ben", &["view_document"]).await;
        let ben = test.actor(reader).await;
        let words = ["Boathouse", "Sandwiches", "Storeroom"];
        for (number, output) in [(7, AS_DOCUMENT), (8, IN_PLACE_OF_THE_OLD)] {
            let values = ImportValues {
                title: Some("The contract".into()),
                tags: vec![tag],
                grants: grants(holders(&[reader], &[]), holders(&[], &[])),
                archive_serial_number: Some(number),
                ..Default::default()
            };
            let id = world.upload_with("a.pdf", &pdf(&words, false), values).await;
            let edit = PageEdit::Choose {
                results: vec![vec![choice(1, 0)], vec![choice(3, 0), choice(2, 0)]],
                output,
            };
            let (record, new) = world.edit(&[id], edit).await;
            is_success(&record, "edit_pdf", 1);
            assert_eq!(world.pages(new[0]).await, upright(&["Boathouse"]));
            assert_eq!(world.pages(new[1]).await, upright(&["Storeroom", "Sandwiches"]));
            for (index, new) in new.iter().enumerate() {
                let seen = world.importer.document(&ben, *new).await;
                assert_eq!(seen.title, "The contract");
                let document = world.document(*new).await;
                assert_eq!(document.tags, [tag]);
                // Nobody can say which one has the page with the number.
                assert_eq!(document.archive_serial_number, None);
                let name = document.versions[0].original_name.clone();
                assert_eq!(name, Some(format!("{id}_edit_{}.pdf", index + 1)));
            }
            assert_eq!(world.is_in_trash(id).await, output.deletes_original);
            // Its file is there in both cases.
            assert_eq!(world.pages(id).await, upright(&words));
        }
        world.stop().await;
    }

    async fn a_single_new_document_gets_the_number_of_the_old_one(database: TestDatabase) {
        let world = World::new(database).await;
        let values = ImportValues {
            title: Some("The contract".into()),
            archive_serial_number: Some(7),
            ..Default::default()
        };
        let content = pdf(&["Boathouse", "Storeroom"], false);
        let id = world.upload_with("a.pdf", &content, values).await;
        let output = PageOutput { has_metadata: false, ..IN_PLACE_OF_THE_OLD };
        let edit = PageEdit::Choose { results: vec![vec![choice(2, 0)]], output };
        let (_, new) = world.edit(&[id], edit).await;
        let document = world.document(new[0]).await;
        assert_eq!(document.archive_serial_number, Some(7));
        assert_eq!(document.title, format!("{id}_edit_1"));
        assert!(world.is_in_trash(id).await);
        world.stop().await;
    }

    async fn a_password_goes_away_and_stays_nowhere(database: TestDatabase) {
        // The log begins here at the latest.
        log_of("");
        let world = World::new(database).await;
        let (right, wrong) = (random_password(), random_password());
        let paths = ["plain.pdf", "locked.pdf"].map(|name| world.importer.path(name));
        fs::write(&paths[0], pdf(&["Boathouse"], false)).unwrap();
        let [plain, locked] = paths.each_ref().map(|path| path.to_str().unwrap());
        run("qpdf", &["--encrypt", &right, &right, "256", "--", plain, locked]);
        let locked = fs::read(locked).unwrap();
        let id = world.upload_with("a.pdf", &locked, ImportValues::default()).await;
        let open = world.upload("b.pdf", &["Storeroom"]).await;
        let remove = |password: &str| PageEdit::RemovePassword {
            password: FilePassword(password.into()),
            output: AS_VERSION,
        };

        let (record, new) = world.edit(&[id], remove(&wrong)).await;
        assert_eq!((record.status.as_str(), new.len()), ("failure", 0));
        let reason = format!("{id} (the password is wrong)");
        let message = format!("Nothing was changed. Depaper could not do this for: {reason}.");
        assert_eq!(record.message(), message);
        assert_eq!(world.document(id).await.versions.len(), 1);

        let (record, new) = world.edit(&[id, open], remove(&right)).await;
        is_success(&record, "remove_password", 2);
        let left_out = json!([{ "document_id": open, "reason": "no_password" }]);
        assert_eq!(record.result["left_out"], left_out);
        assert_eq!(world.pages(new[0]).await, upright(&["Boathouse"]));
        assert_eq!(world.document(id).await.current_file_id, new[0]);
        assert_eq!(world.importer.original(id).await.1, locked);

        let other = world.upload_with("c.pdf", &locked, ImportValues::default()).await;
        let edit = PageEdit::RemovePassword {
            password: FilePassword(right.clone()),
            output: IN_PLACE_OF_THE_OLD,
        };
        let (_, new) = world.edit(&[other], edit).await;
        assert_eq!(world.pages(new[0]).await, upright(&["Boathouse"]));
        assert!(world.is_in_trash(other).await);
        assert_eq!(world.importer.original(other).await.1, locked);

        let records = format!("{:?}", world.importer.records().await);
        for (name, text) in [("records", records), ("log", log_of(""))] {
            let is_known = [&right, &wrong].iter().any(|password| text.contains(&password[..32]));
            assert!(!is_known, "the {name} has a password");
        }
        world.stop().await;
    }

    /// The next server cannot go on without the password. The open copy must not
    /// stay on the disk for a document that still has its protection.
    async fn no_open_copy_stays_after_the_end_of_a_server(database: TestDatabase) {
        use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};

        let World { importer, working, actor, user } = World::new(database).await;
        let password = random_password();
        let paths = ["plain.pdf", "locked.pdf"].map(|name| importer.path(name));
        let mut documents = Vec::new();
        for word in ["Boathouse", "Storeroom"] {
            fs::write(&paths[0], pdf(&[word], false)).unwrap();
            let [plain, locked] = paths.each_ref().map(|path| path.to_str().unwrap());
            run("qpdf", &["--encrypt", &password, &password, "256", "--", plain, locked]);
            let values = ImportValues { owner_id: Some(user), ..Default::default() };
            let name = format!("{word}.pdf");
            let content = fs::read(locked).unwrap();
            let task = working.upload(&actor, &name, &content, values).await.unwrap();
            let record = importer.end_of(&task).await;
            documents.push(record.result["document_id"].as_i64().unwrap());
        }
        working.stop().await;
        assert_eq!(importer.files("data"), [""; 0]);

        let request = PageRequest {
            edit: PageEdit::RemovePassword {
                password: FilePassword(password.clone()),
                output: IN_PLACE_OF_THE_OLD,
            },
            mode: SourceMode::LatestVersion,
            trigger: Trigger::ApiUpload,
        };
        let selection = DocumentSelection::Ids(documents.clone());
        let imports = importer.imports();
        let task = imports.start_page_edit(&actor, &selection, &request).await.unwrap();
        assert_eq!(importer.files("data").len(), 2);
        // A server takes the task, and the computer loses its power.
        let take = Query::update()
            .table(Alias::new("depaper_tasks"))
            .value(Alias::new("status"), "started")
            .value(Alias::new("started_at"), Expr::col(Alias::new("created_at")))
            .value(Alias::new("claimed_by"), uuid::Uuid::new_v4().to_string())
            .and_where(Expr::col(Alias::new("task_id")).eq(task.as_str()))
            .take();
        let mut connection = importer.test.database.connection().await.unwrap();
        assert_eq!(connection.execute(&take).await.unwrap(), 1);
        drop(connection);

        let working = importer.start().await;
        let record = importer.end_of(&task).await;
        assert_eq!(record.status, "failure");
        let message = record.message();
        assert!(message.ends_with("Nothing was changed. Send the password again."), "{message}");
        let world = World { importer, working, actor, user };
        for id in documents {
            assert!(!world.is_in_trash(id).await);
            assert_eq!(world.document(id).await.versions.len(), 1);
        }
        world.stop().await;
    }

    async fn joined_documents_have_the_values_of_one(database: TestDatabase) {
        let world = World::new(database).await;
        let tag = world.test().tag("Rent", None).await;
        let title = "x".repeat(127);
        let values = ImportValues {
            title: Some(title.clone()),
            tags: vec![tag],
            archive_serial_number: Some(9),
            ..Default::default()
        };
        let a = pdf(&["Boathouse", "Sandwiches"], true);
        let a = world.upload_with("a.pdf", &a, values).await;
        let numbered = || ImportValues { archive_serial_number: Some(5), ..Default::default() };
        let b = world.upload_with("b.pdf", &pdf(&["Storeroom"], true), numbered()).await;
        let text = world.upload_with("c.txt", b"Only a text", ImportValues::default()).await;

        let merge = Merge { metadata_from: Some(a), ..Default::default() };
        let (record, new) = world.edit(&[b, a], PageEdit::Merge(merge)).await;
        is_success(&record, "merge", 2);
        // A PDF has one list of bookmarks.
        assert_eq!(record.result["without_bookmarks"], json!([a]));
        let words = ["Storeroom", "Boathouse", "Sandwiches"];
        assert_eq!(world.pages(new[0]).await, upright(&words));
        let document = world.document(new[0]).await;
        assert_eq!(document.title, format!("{} (merged)", &title[..118]));
        assert_eq!((&document.tags[..], document.archive_serial_number), (&[tag][..], None));
        let name = document.versions[0].original_name.clone();
        assert_eq!(name, Some(format!("{b}_{a}_merged.pdf")));
        assert!(!world.is_in_trash(a).await && !world.is_in_trash(b).await);

        let merge = Merge { deletes_originals: true, ..merge };
        let (record, new) = world.edit(&[b, text, a], PageEdit::Merge(merge)).await;
        is_success(&record, "merge", 3);
        let left_out = json!([{ "document_id": text, "reason": "not_a_pdf" }]);
        assert_eq!(record.result["left_out"], left_out);
        assert_eq!(world.pages(new[0]).await, upright(&words));
        assert_eq!(world.document(new[0]).await.archive_serial_number, Some(9));
        assert!(world.is_in_trash(a).await && world.is_in_trash(b).await);
        // It is not in the result, so it stays.
        assert!(!world.is_in_trash(text).await);
        // The other number is free.
        world.upload_with("d.pdf", &pdf(&["Lighthouse"], false), numbered()).await;

        // Without one PDF, nothing happens.
        let merge = Merge { metadata_from: None, ..merge };
        let (record, new) = world.edit(&[text], PageEdit::Merge(merge)).await;
        is_success(&record, "merge", 1);
        assert_eq!((new.len(), world.is_in_trash(text).await), (0, false));
        world.stop().await;
    }

    /// The user could delete the document when the operation began.
    async fn the_old_document_stays_without_the_right_to_delete_it(database: TestDatabase) {
        let world = World::new(database).await;
        let id = world.upload("a.pdf", &["Boathouse", "Storeroom"]).await;
        let system = world.test().database.system();
        let statement = "DELETE FROM depaper_user_permissions WHERE code = 'delete_document'";
        world.test().sql(&when_titled(system, &format!("{id}_edit_1"), statement)).await;
        let edit = PageEdit::Choose {
            results: vec![vec![choice(1, 0)], vec![choice(2, 0)]],
            output: PageOutput { has_metadata: false, ..IN_PLACE_OF_THE_OLD },
        };
        let (record, new) = world.edit(&[id], edit).await;
        is_success(&record, "edit_pdf", 1);
        assert_eq!(new.len(), 2);
        assert!(!world.is_in_trash(id).await);
        let kept = json!([{ "document_id": id, "reason": "no_right" }]);
        assert_eq!(world.kept(2).await, [kept]);
        world.stop().await;
    }

    /// Somebody stores a version after the operation has read the document, and
    /// before its last import ends. The new documents do not have these pages.
    async fn a_document_with_a_newer_version_does_not_go(database: TestDatabase) {
        let world = World::new(database).await;
        let password = random_password();
        let paths = ["plain.pdf", "locked.pdf"].map(|name| world.importer.path(name));
        fs::write(&paths[0], pdf(&["Lighthouse"], false)).unwrap();
        let [plain, locked] = paths.each_ref().map(|path| path.to_str().unwrap());
        run("qpdf", &["--encrypt", &password, &password, "256", "--", plain, locked]);
        let locked = fs::read(locked).unwrap();
        let locked = world.upload_with("a.pdf", &locked, ImportValues::default()).await;
        let edited = world.upload("b.pdf", &["Boathouse", "Storeroom"]).await;
        let numbered = ImportValues { archive_serial_number: Some(9), ..Default::default() };
        let joined = pdf(&["Sandwiches"], false);
        let joined = world.upload_with("c.pdf", &joined, numbered).await;
        let other = world.upload("d.pdf", &["Allotment"]).await;
        let unlock = |output| {
            PageEdit::RemovePassword { password: FilePassword(password.clone()), output }
        };
        let turn = || PageEdit::Turn { degrees: 90 };
        let mut changes = Vec::new();
        for (id, edit) in [(locked, unlock(AS_VERSION)), (edited, turn()), (joined, turn())] {
            let (_, new) = world.edit(&[id], edit).await;
            let newest = |file| {
                format!("UPDATE depaper_documents SET current_file_id = {file} WHERE id = {id}")
            };
            // This version is not there yet.
            world.test().sql(&newest(id)).await;
            changes.push(newest(new[0]));
        }
        // The task of an import begins when the operation has made its files.
        let system = world.test().database.system();
        let begins = ("depaper_tasks", "kind", "consume_file");
        world.test().sql(&when_added(system, begins, &changes.join("; "))).await;

        let merge = Merge {
            metadata_from: Some(joined),
            deletes_originals: true,
            ..Default::default()
        };
        let split = || PageEdit::Choose {
            results: vec![vec![choice(1, 0)], vec![choice(2, 0)]],
            output: IN_PLACE_OF_THE_OLD,
        };
        let first = "UPDATE depaper_documents SET current_file_id = id WHERE id =";
        for (documents, edit, count) in [
            (&[edited][..], split(), 2),
            (&[other, joined], PageEdit::Merge(merge), 1),
            (&[locked], unlock(IN_PLACE_OF_THE_OLD), 1),
        ] {
            for id in [edited, joined, locked] {
                world.test().sql(&format!("{first} {id}")).await;
            }
            let new = world.edit_and_keep(documents, edit, count, other).await;
            assert_eq!(world.document(new[0]).await.archive_serial_number, None);
        }
        assert_eq!(world.document(joined).await.archive_serial_number, Some(9));

        // These two have their file from the request, and not from the start of
        // the work. The version comes between the two.
        let begins = ("depaper_tasks", "kind", "bulk_update");
        world.test().sql(&when_added(system, begins, &changes.join("; "))).await;
        for (id, edit, count) in [
            (edited, split(), 2),
            (locked, unlock(IN_PLACE_OF_THE_OLD), 1),
        ] {
            world.test().sql(&format!("{first} {id}")).await;
            world.edit_and_keep(&[id], edit, count, other).await;
        }

        // The user has selected the first version, and has seen that there is
        // another one. So this is no surprise.
        let request = PageRequest {
            edit: split(),
            mode: SourceMode::ExplicitSelection,
            trigger: Trigger::ApiUpload,
        };
        assert_ne!(world.document(edited).await.current_file_id, edited);
        let before = world.importer.records().await.len();
        let selection = DocumentSelection::Ids(vec![edited]);
        let imports = &world.working.imports;
        let task = imports.start_page_edit(&world.actor, &selection, &request).await.unwrap();
        let (_, new) = world.results(before, &task).await;
        assert_eq!(world.pages(new[0]).await, upright(&["Boathouse"]));
        assert!(world.is_in_trash(edited).await);
        assert!(world.kept(2).await.is_empty());
        world.stop().await;
    }

    async fn a_skipped_output_keeps_the_old_document_without_a_pending_edit(database: TestDatabase) {
        let world = World::new(database).await;
        let id = world.upload("a.pdf", &["Boathouse", "Storeroom"]).await;
        crate::skip_at_start(&world.importer, "*_edit_2.pdf").await;
        let edit = PageEdit::Choose {
            results: vec![vec![choice(1, 0)], vec![choice(2, 0)]],
            output: PageOutput { has_metadata: false, ..IN_PLACE_OF_THE_OLD },
        };
        let before = world.importer.records().await.len();
        let task = world.start(&world.actor, &[id], edit).await.unwrap();
        world.importer.end_of(&task).await;
        let mut ends = Vec::new();
        for (import, _) in world.importer.records().await.split_off(before + 1) {
            ends.push(world.importer.end_of(&import).await);
        }
        assert_eq!(ends.len(), 2);
        assert!(ends[0].result["document_id"].is_number());
        assert_eq!(ends[1].result["workflow_skipped"], true, "{ends:?}");
        assert!(!world.is_in_trash(id).await);
        is_success(&world.importer.record(&task).await, "edit_pdf", 1);
        world.working.stop().await;
    }

    async fn the_old_document_stays_after_a_failed_import(database: TestDatabase) {
        let world = World::new(database).await;
        let id = world.upload("a.pdf", &["Boathouse", "Storeroom"]).await;
        let system = world.test().database.system();
        let failure = match system {
            System::Sqlite => "SELECT RAISE(ABORT, 'refused by the test')",
            System::Postgres => "RAISE EXCEPTION 'refused by the test'",
            System::MariaDb => "SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'refused by the test'",
        };
        world.test().sql(&when_titled(system, &format!("{id}_edit_2"), failure)).await;
        let edit = PageEdit::Choose {
            results: vec![vec![choice(1, 0)], vec![choice(2, 0)]],
            output: PageOutput { has_metadata: false, ..IN_PLACE_OF_THE_OLD },
        };
        let before = world.importer.records().await.len();
        let task = world.start(&world.actor, &[id], edit).await.unwrap();
        world.importer.end_of(&task).await;
        let mut ends = Vec::new();
        for (import, _) in world.importer.records().await.split_off(before + 1) {
            ends.push(world.importer.end_of(&import).await);
        }
        let states: Vec<_> = ends.iter().map(|end| end.status.as_str()).collect();
        assert_eq!(states, ["success", "failure"]);
        assert!(!world.is_in_trash(id).await);
        // The new file with the second page waits for the user.
        let kept = fs::read(world.importer.kept_file(&ends[1])).unwrap();
        assert_eq!(pages(world.importer.folder.path(), &kept), upright(&["Storeroom"]));
        is_success(&world.importer.record(&task).await, "edit_pdf", 1);
        world.working.stop().await;
    }

    async fn a_shared_right_is_enough_only_to_join(database: TestDatabase) {
        let world = World::new(database).await;
        let test = world.test();
        let (user, _) = test.user("ben", &EVERYTHING).await;
        let ben = test.actor(user).await;
        let mut ids = Vec::new();
        for word in ["Boathouse", "Storeroom"] {
            let shared = ImportValues {
                grants: grants(holders(&[user], &[]), holders(&[user], &[])),
                ..Default::default()
            };
            ids.push(world.upload_with("a.pdf", &pdf(&[word], false), shared).await);
        }
        let choose = |output| PageEdit::Choose { results: vec![vec![choice(1, 0)]], output };
        let password = FilePassword(random_password());
        let deleting = Merge { deletes_originals: true, ..Default::default() };
        for (documents, edit) in [
            (&ids[..], PageEdit::Turn { degrees: 90 }),
            (&ids[..1], choose(AS_VERSION)),
            (&ids[..1], choose(AS_DOCUMENT)),
            (&ids[..], PageEdit::RemovePassword { password, output: AS_VERSION }),
            (&ids[..], PageEdit::Merge(deleting)),
        ] {
            let refused = world.start(&ben, documents, edit).await;
            assert!(matches!(refused, Err(Error::Forbidden(_))), "{refused:?}");
        }
        let versions = VersionMerge {
            documents: ids.clone(),
            root: ids[0],
            label: None,
            trigger: Trigger::ApiUpload,
        };
        let refused = world.working.imports.start_version_merge(&ben, &versions).await;
        assert!(matches!(refused, Err(Error::Forbidden(_))), "{refused:?}");

        let before = world.importer.records().await.len();
        let task = world.start(&ben, &ids, PageEdit::Merge(Merge::default())).await.unwrap();
        let (_, new) = world.results(before, &task).await;
        assert_eq!(world.pages(new[0]).await, upright(&["Boathouse", "Storeroom"]));
        // It belongs to the user who joined them.
        let owners = test.owners("depaper_documents").await;
        assert_eq!(owners, [Some(world.user), Some(world.user), Some(user)]);
        world.stop().await;
    }

    async fn no_open_copy_stays_if_its_task_is_refused(database: TestDatabase) {
        let refusal = match database.settings.system() {
            System::Sqlite => "SELECT RAISE(ABORT, 'refused by the test')",
            System::Postgres => "RAISE EXCEPTION 'refused by the test'",
            System::MariaDb => "SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'refused by the test'",
        };
        no_open_copy_stays(database, refusal).await;
    }

    /// Each request was small enough for the queue, and they all waited.
    async fn waiting_operations_cannot_fill_the_queue_together(database: TestDatabase) {
        let World { importer, working, actor, user } = World::new(database).await;
        let password = random_password();
        let locked = locked(&importer, "Storeroom", &password);
        let mut ids = Vec::new();
        for content in [pdf(&["Boathouse", "Storeroom"], false), locked] {
            let values = ImportValues { owner_id: Some(user), ..Default::default() };
            let task = working.upload(&actor, "a.pdf", &content, values).await.unwrap();
            let record = importer.end_of(&task).await;
            ids.push(record.result["document_id"].as_i64().unwrap());
        }
        working.stop().await;
        let imports = importer.imports();
        let two = PageEdit::Choose {
            results: vec![vec![choice(1, 0)], vec![choice(2, 0)]],
            output: IN_PLACE_OF_THE_OLD,
        };
        let open = PageEdit::RemovePassword {
            password: FilePassword(password),
            output: IN_PLACE_OF_THE_OLD,
        };
        let mut tasks = Vec::new();
        for (&id, edit) in ids.iter().zip([two, open]) {
            let request = PageRequest {
                edit,
                mode: SourceMode::LatestVersion,
                trigger: Trigger::ApiUpload,
            };
            let selection = DocumentSelection::Ids(vec![id]);
            tasks.push(imports.start_page_edit(&actor, &selection, &request).await.unwrap());
        }
        // As many as can wait. They come after the two operations.
        assert_eq!(depaper_core::MOST_WAITING, 10_000);
        let digits: String = (1..10).map(|digit| format!("UNION ALL SELECT {digit} ")).collect();
        let waiting = format!(
            "INSERT INTO depaper_tasks (task_id, kind, trigger_source, status, created_at, input, \
             attempt, is_acknowledged, owner_id) \
             WITH d AS (SELECT 0 AS i {digits}) \
             SELECT CONCAT('waits-', a.i, b.i, c.i, d.i), 'consume_file', 'api_upload', \
             'pending', 9000000000000000, '{{}}', 1, FALSE, {user} FROM d AS a, d AS b, d AS c, d"
        );
        importer.test.sql(&waiting).await;

        let working = importer.start().await;
        for task in tasks {
            let record = importer.end_of(&task).await;
            assert_eq!(record.status, "failure", "{record:?}");
            assert_eq!(record.result["error_type"], "TooManyImports");
            let message = record.message();
            assert!(message.starts_with("Nothing was changed. Too many of your files"), "{message}");
        }
        working.stop().await;
        // Only this test needs them to wait.
        let end = "UPDATE depaper_tasks SET status = 'revoked' WHERE task_id LIKE 'waits-%'";
        importer.test.sql(end).await;
        let working = importer.start().await;
        let world = World { importer, working, actor, user };
        for id in ids {
            assert!(!world.is_in_trash(id).await);
            assert_eq!(world.document(id).await.versions.len(), 1);
        }
        world.stop().await;
    }
}

/// The task has the names of the open copies. Without it, nobody would remove
/// them before the next start.
async fn no_open_copy_stays(database: TestDatabase, failure: &str) {
    let world = World::new(database).await;
    let password = random_password();
    let locked = locked(&world.importer, "Boathouse", &password);
    let id = world
        .upload_with("a.pdf", &locked, ImportValues::default())
        .await;
    let system = world.test().database.system();
    let row = ("depaper_tasks", "kind", "bulk_update");
    world.test().sql(&when_added(system, row, failure)).await;
    let edit = PageEdit::RemovePassword {
        password: FilePassword(password),
        output: IN_PLACE_OF_THE_OLD,
    };
    let refused = world.start(&world.actor, &[id], edit).await;
    assert!(matches!(refused, Err(Error::Database(_))), "{refused:?}");
    assert_eq!(world.importer.files("data"), [""; 0]);
    world.stop().await;
}

/// The request gets no answer, but it did not reach its commit.
#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn no_open_copy_stays_after_a_cut_connection_with_postgres() {
    let database = TestDatabase::create(System::Postgres).await;
    let cut = "PERFORM pg_terminate_backend(pg_backend_pid())";
    no_open_copy_stays(database, cut).await;
}

#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn no_open_copy_stays_after_a_cut_connection_with_mariadb() {
    let database = TestDatabase::create(System::MariaDb).await;
    no_open_copy_stays(database, "KILL CONNECTION CONNECTION_ID()").await;
}

/// A PDF with one page and a password.
fn locked(importer: &Importer, word: &str, password: &str) -> Vec<u8> {
    let paths = ["plain.pdf", "locked.pdf"].map(|name| importer.path(name));
    fs::write(&paths[0], pdf(&[word], false)).unwrap();
    let [plain, locked] = paths.each_ref().map(|path| path.to_str().unwrap());
    run(
        "qpdf",
        &["--encrypt", password, password, "256", "--", plain, locked],
    );
    fs::read(locked).unwrap()
}

/// qpdf can end with success although the disk was full.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_file_with_a_missing_part_replaces_nothing() {
    let mut world = World::new(TestDatabase::create(System::Sqlite).await).await;
    let password = random_password();
    let words = ["Boathouse", "Sandwiches", "Storeroom"];
    let ids = [
        world.upload("a.pdf", &words).await,
        world.upload("b.pdf", &["Lighthouse"]).await,
    ];
    let protected = locked(&world.importer, "Harborside", &password);
    let protected = world
        .upload_with("c.pdf", &protected, ImportValues::default())
        .await;

    let real = world.importer.programs.qpdf.clone();
    let script = format!(
        r#"'{}' "$@" || exit $?
for file; do :; done
case "$file" in result.pdf) truncate -s -200 "$file" ;; esac"#,
        real.display()
    );
    world.importer.programs.qpdf = world.importer.program("cutting-qpdf", &script);
    let cutting = world.importer.start().await;
    std::mem::replace(&mut world.working, cutting).stop().await;

    let choose = PageEdit::Choose {
        results: vec![vec![choice(1, 0)], vec![choice(3, 0)]],
        output: IN_PLACE_OF_THE_OLD,
    };
    let deleting = Merge {
        deletes_originals: true,
        ..Default::default()
    };
    for (documents, edit) in [
        (&ids[..], PageEdit::Turn { degrees: 90 }),
        (&ids[..1], choose),
        (&ids[..], PageEdit::Merge(deleting)),
    ] {
        let (record, new) = world.edit(documents, edit).await;
        assert_eq!((record.status.as_str(), new.len()), ("failure", 0));
        let message = record.message();
        assert!(message.starts_with("Nothing was changed."), "{message}");
    }
    let edit = PageEdit::RemovePassword {
        password: FilePassword(password),
        output: IN_PLACE_OF_THE_OLD,
    };
    let refused = world.start(&world.actor, &[protected], edit).await;
    assert!(matches!(refused, Err(Error::Processing(_))), "{refused:?}");
    for id in ids.into_iter().chain([protected]) {
        assert!(!world.is_in_trash(id).await);
        assert_eq!(world.document(id).await.versions.len(), 1);
    }
    assert_eq!(world.pages(ids[0]).await, upright(&words));
    world.stop().await;
}
