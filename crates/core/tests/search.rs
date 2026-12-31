//! The search finds what the database has, for the user who asks, after every
//! change and every accident.

mod common;
#[path = "common/files.rs"]
mod files;
#[path = "common/log.rs"]
mod log;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use common::documents::insert;
use common::{
    NewDocument, NewFile, Test, TestDatabase, everything, grants, holders, input, named, owned_by,
};
use depaper_core::{
    Actor, Archive, Correspondent, CustomField, CustomFieldInput, DataType, Document,
    DocumentInput, Error, Language, Rebuild, SearchHit, SearchIndex, SearchOrder, SearchResult,
    SearchStatus, SearchText, SharingInput, Tag, TagInput, Within,
};
use depaper_database::sea_query::{Alias, Query};
use depaper_texts::Text;
use files::Files;
use jiff::tz::TimeZone;
use log::Log;
use serde_json::{Value, json};
use tokio::task::JoinHandle;

/// The part of a server that belongs to the search. It ends like after a hard
/// kill when the test drops it.
struct Server {
    archive: Archive,
    keeper: JoinHandle<()>,
    log: Log,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.keeper.abort();
        if std::thread::panicking() {
            eprintln!("{}", self.log.lines("").join("\n"));
        }
    }
}

const ENGLISH: Option<Language> = Some(Language::English);

/// How long the tests wait for the index.
const LONGEST: Duration = Duration::from_secs(120);

fn archive(test: &Test, folder: &Path, language: Option<Language>) -> Archive {
    let index = SearchIndex::new(folder.into(), language, TimeZone::UTC, None);
    test.archive.clone().with_search(index)
}

fn start(test: &Test, folder: &Path, language: Option<Language>) -> Server {
    let log = Log::start();
    let archive = archive(test, folder, language);
    let keeping = archive.clone();
    let keeper = tokio::spawn(async move { keeping.keep_search_index().await });
    Server {
        archive,
        keeper,
        log,
    }
}

fn words(text: &str) -> SearchText {
    SearchText {
        words: Some((text.into(), Within::TitleAndContent)),
        query: None,
    }
}

fn query(text: &str) -> SearchText {
    SearchText {
        words: None,
        query: Some(text.into()),
    }
}

impl Server {
    fn status(&self) -> SearchStatus {
        self.archive.search_index().unwrap().state().status
    }

    /// Waits until searches find everything.
    async fn ready(&self) {
        let start = Instant::now();
        while self.status() != SearchStatus::Complete {
            let state = self.archive.search_index().unwrap().state();
            assert!(start.elapsed() < LONGEST, "{state:?}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    async fn search(&self, actor: &Actor, text: &SearchText) -> SearchResult {
        self.archive.search(actor, text).await.unwrap()
    }

    /// A result without a warning. A busy computer needs some tries.
    async fn whole(&self, actor: &Actor, text: &SearchText) -> SearchResult {
        let start = Instant::now();
        loop {
            let result = self.search(actor, text).await;
            if result.warning.is_none() {
                return result;
            }
            assert!(start.elapsed() < LONGEST, "{:?}", result.warning);
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// The IDs of all found documents, the best first.
    async fn find(&self, actor: &Actor, text: &SearchText) -> Vec<i64> {
        let result = self.whole(actor, text).await;
        let (ids, _) = self.list(actor, &result, SearchOrder::BestFirst).await;
        ids
    }

    /// The IDs on all pages, and the hits of the first one.
    async fn list(
        &self,
        actor: &Actor,
        result: &SearchResult,
        order: SearchOrder,
    ) -> (Vec<i64>, Vec<SearchHit>) {
        let list = self.archive.list_found(actor, result, order, everything());
        let list = list.await.unwrap();
        let ids = list.all_ids.unwrap();
        assert_eq!(list.count, ids.len() as u64);
        let on_page: Vec<_> = list.objects.iter().map(|found| found.object.id).collect();
        assert!(ids.starts_with(&on_page));
        let hits = list
            .objects
            .into_iter()
            .filter_map(|found| found.object.hit);
        (ids, hits.collect())
    }
}

async fn change(test: &Test, id: i64, input: DocumentInput) {
    let opened = test
        .archive
        .open::<Document>(&test.system, id)
        .await
        .unwrap();
    let sharing = SharingInput::default();
    let changed = opened.change(&input, &sharing, Default::default());
    changed.await.unwrap();
}

fn title(title: &str) -> DocumentInput {
    DocumentInput {
        title: Some(title.into()),
        ..Default::default()
    }
}

/// Marks a document as changed, for a test that writes into the tables.
async fn mark(test: &Test, id: i64) {
    change(test, id, DocumentInput::default()).await;
}

fn letter(number: i64) -> NewDocument {
    NewDocument {
        file: NewFile {
            text: format!("number{number} pelican"),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn indexes(folder: &Path) -> Vec<PathBuf> {
    let files = fs::read_dir(folder)
        .unwrap()
        .map(|file| file.unwrap().path());
    files.filter(|path| path.is_dir()).collect()
}

on_every_system! {
    async fn a_change_is_found_at_once(test: TestDatabase) {
        let test = Test::new(test).await;
        let folder = tempfile::tempdir().unwrap();
        let one = letter(1).insert(&test.database).await;
        let two = letter(2).insert(&test.database).await;
        let server = start(&test, folder.path(), ENGLISH);
        let system = &test.system;
        assert_eq!(server.find(system, &words("elican")).await, [two, one]);

        for round in 0..10 {
            change(&test, one, title(&format!("zork{round}"))).await;
            assert_eq!(server.find(system, &query(&format!("title:zork{round}"))).await, [one]);
            if round > 0 {
                let old = format!("zork{}", round - 1);
                assert!(server.find(system, &query(&old)).await.is_empty());
            }
        }
        let content = Some("walrus".into());
        change(&test, one, DocumentInput { content, ..Default::default() }).await;
        assert_eq!(server.find(system, &query("walrus")).await, [one]);
        assert_eq!(server.find(system, &query("pelican")).await, [two]);

        let new = letter(3).insert(&test.database).await;
        mark(&test, new).await;
        assert_eq!(server.find(system, &query("number3")).await, [new]);
        test.archive.move_to_trash(system, two).await.unwrap();
        assert_eq!(server.find(system, &query("pelican")).await, [new]);
        test.sql(&format!("UPDATE depaper_documents SET deleted_at = NULL WHERE id = {two}")).await;
        mark(&test, two).await;
        assert_eq!(server.find(system, &query("pelican")).await, [new, two]);
        assert_eq!(server.status(), SearchStatus::Complete);
    }

    /// A function can forget the stamp, and an old installation can have
    /// documents with a time in the future.
    async fn a_stamp_or_the_time_of_a_change_is_enough(test: TestDatabase) {
        let test = Test::new(test).await;
        let folder = tempfile::tempdir().unwrap();
        let [one, two] = [1, 2].map(letter);
        let (one, two) = (one.insert(&test.database).await, two.insert(&test.database).await);
        let server = start(&test, folder.path(), ENGLISH);
        let system = &test.system;
        assert_eq!(server.find(system, &query("pelican")).await, [two, one]);

        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_micros();
        let rename = |title: &str, time: u128| {
            format!("UPDATE depaper_documents SET title = '{title}', modified_at = {time} WHERE id = {one}")
        };
        test.sql(&rename("walrus", now)).await;
        assert_eq!(server.find(system, &query("walrus")).await, [one]);
        let next_year = now + 365 * 86_400_000_000;
        test.sql(&rename("zebra", next_year)).await;
        assert_eq!(server.find(system, &query("zebra")).await, [one]);

        // Now the stamp is the smaller one of both.
        test.sql(&rename("giraffe", next_year)).await;
        let mut connection = test.database.connection().await.unwrap();
        common::documents::mark(&mut connection, one).await;
        drop(connection);
        assert_eq!(server.find(system, &query("giraffe")).await, [one]);
        assert!(server.find(system, &query("zebra")).await.is_empty());
    }

    async fn everything_about_a_document_is_found(test: TestDatabase) {
        let test = Test::new(test).await;
        let system = &test.system;
        let (anna, _) = test.user("anna", &["view_document"]).await;
        let bank = test.create::<Correspondent>(named("River Bank")).await.object.label.id;
        let invoice = test.document_type("Invoice", SharingInput::default()).await;
        let tag = test.tag("Tax", None).await;
        let document = NewDocument {
            correspondent: Some(bank),
            document_type: Some(invoice),
            tags: vec![tag],
            archive_serial_number: Some(17),
            file: NewFile {
                original_name: Some("first.pdf".into()),
                checksum: Some("ab".repeat(32)),
                page_count: Some(9),
                ..Default::default()
            },
            ..NewDocument::titled("Offer")
        };
        let document = document.insert(&test.database).await;
        let other = NewDocument::titled("Other").insert(&test.database).await;
        let version = NewFile {
            text: "The walrus version".into(),
            original_name: Some("second.pdf".into()),
            page_count: Some(4),
            ..Default::default()
        };
        let version = version.insert_version(&test.database, document).await;
        let mut connection = test.database.connection().await.unwrap();
        let select = r#"{"select_options":[{"id":"x1","label":"Blue whale"}]}"#;
        for (id, name, data_type, data) in [
            (1_i64, "Colour of animal", "select", Some(select)),
            (2, "Paid", "boolean", None),
            (3, "Due", "date", None),
            (4, "Empty", "string", None),
            (5, "Linked", "documentlink", None),
            (6, "Amount", "monetary", None),
            (7, "Weight", "float", None),
        ] {
            insert(&mut connection, "depaper_custom_fields", [
                ("id", id.into()),
                ("name", name.into()),
                ("name_sort", name.to_lowercase().into()),
                ("name_fold", name.to_lowercase().into()),
                ("data_type", data_type.into()),
                ("extra_data", data.into()),
                ("created_at", 1_i64.into()),
            ]).await;
            let nothing = Option::<String>::None;
            insert(&mut connection, "depaper_custom_field_values", [
                ("document_id", document.into()),
                ("field_id", id.into()),
                ("added_at", id.into()),
                ("is_empty", (id == 4).into()),
                ("text_value", match id {
                    1 => "x1".into(),
                    6 => "EUR99.50".into(),
                    _ => nothing.into(),
                }),
                ("number_value", (id == 7).then_some(12.5).into()),
                ("boolean_value", (id == 2).then_some(true).into()),
            ]).await;
        }
        insert(&mut connection, "depaper_document_links", [
            ("document_id", document.into()),
            ("field_id", 5_i64.into()),
            ("linked_document_id", other.into()),
            ("position", 0.into()),
        ]).await;
        let note = |id: i64, text: &'static str, file: Option<i64>| [
            ("id", id.into()),
            ("document_id", document.into()),
            ("file_id", file.into()),
            ("author_id", anna.into()),
            ("created_at", id.into()),
            ("format", "plain".into()),
            ("content", text.into()),
        ];
        insert(&mut connection, "depaper_notes", note(1, "Ask the zebra", None)).await;
        insert(&mut connection, "depaper_notes", note(2, "Only for the giraffe", Some(document))).await;
        for (file, value) in [(document, "OLD-1"), (version, "NEW-2")] {
            insert(&mut connection, "depaper_document_barcodes", [
                ("file_id", file.into()),
                ("position", 0.into()),
                ("page", 1.into()),
                ("value", value.into()),
                ("format", "QRCode".into()),
            ]).await;
        }
        drop(connection);
        test.sql("UPDATE depaper_custom_field_values SET date_value = '2025-03-14' WHERE field_id = 3").await;

        let folder = tempfile::tempdir().unwrap();
        let server = start(&test, folder.path(), ENGLISH);
        for (text, is_found) in [
            ("title:offer", true),
            ("walrus", true),
            // The text of the first version.
            ("content:letter", false),
            ("correspondent:river", true),
            ("type:invoice", true),
            ("tag:tax", true),
            ("asn:17", true),
            ("page_count:4", true),
            ("page_count:9", false),
            ("num_notes:1", true),
            ("notes:zebra", true),
            ("notes:giraffe", false),
            ("notes.user:anna", true),
            ("original_filename:first.pdf", true),
            ("original_filename:second.pdf", false),
            ("created:2024-03-31", true),
            ("added:2023-11-14", true),
            ("custom_fields:whale", true),
            ("custom_fields:x1", false),
            ("custom_fields:true", true),
            ("custom_fields:2025-03-14", true),
            ("custom_fields:EUR99.50", true),
            ("custom_fields:12.5", true),
            ("custom_fields.name:animal", true),
            ("custom_fields.name:empty", false),
            ("barcodes:NEW-2", true),
            ("barcodes:OLD-1", false),
        ] {
            let found = server.find(system, &query(text)).await;
            assert_eq!(found.contains(&document), is_found, "{text}");
        }
        let checksum = "ab".repeat(32);
        assert_eq!(server.find(system, &query(&format!("checksum:{checksum}"))).await, [document]);
        assert_eq!(server.find(system, &query(&format!("custom_fields:{other}"))).await, [document]);

        // The names are not in the index, so a new one needs no new entries.
        test.search_updates().await;
        test.change::<Correspondent>(bank, named("Savings")).await;
        assert!(test.search_updates().await.is_empty());
        assert_eq!(server.find(system, &query("correspondent:savings")).await, [document]);
        assert!(server.find(system, &query("river")).await.is_empty());
        test.sql(&format!("UPDATE depaper_users SET username = 'annabel' WHERE id = {anna}")).await;
        assert_eq!(server.find(system, &query("notes.user:annabel")).await, [document]);
        test.archive.delete::<Correspondent>(system, bank).await.unwrap();
        assert!(server.find(system, &query("correspondent:savings")).await.is_empty());
        let parent = test.tag("Upper", None).await;
        let input = TagInput { parent_id: Some(Some(parent)), ..Default::default() };
        test.change::<Tag>(tag, input).await;
        assert_eq!(server.find(system, &query("tag:upper")).await, [document]);
    }

    async fn a_change_of_a_field_or_a_link_is_found(test: TestDatabase) {
        let test = Test::new(test).await;
        let system = &test.system;
        let field = |name: &str, data_type, extra_data: Value| CustomFieldInput {
            name: Some(name.into()),
            data_type: Some(data_type),
            extra_data: Some(extra_data),
            ..Default::default()
        };
        let choices = |labels: &[(&str, &str)]| {
            let options = labels.iter().map(|(id, label)| json!({ "id": id, "label": label }));
            field("State", DataType::Select, json!({ "select_options": options.collect::<Vec<_>>() }))
        };
        let state = test.create::<CustomField>(choices(&[("a", "one"), ("b", "two")])).await.object.id;
        let links = field("Links", DataType::DocumentLink, Value::Null);
        let links = test.create::<CustomField>(links).await.object.id;
        let document = letter(1).insert(&test.database).await;
        let other = letter(2).insert(&test.database).await;
        let folder = tempfile::tempdir().unwrap();
        let server = start(&test, folder.path(), ENGLISH);
        let find = async |text: &str| server.find(system, &query(text)).await;
        let values = |values: Vec<(i64, Value)>| DocumentInput {
            custom_fields: Some(values),
            ..Default::default()
        };
        change(&test, document, values(vec![(state, "a".into()), (links, json!([other]))])).await;
        assert_eq!(find("custom_fields:one").await, [document]);
        assert_eq!(find(&format!("custom_fields:{document}")).await, [other]);
        test.change::<CustomField>(state, choices(&[("a", "uno"), ("b", "two")])).await;
        assert_eq!(find("custom_fields:uno").await, [document]);
        assert!(find("custom_fields:one").await.is_empty());
        test.change::<CustomField>(state, choices(&[("b", "two")])).await;
        assert!(find("custom_fields:uno").await.is_empty());
        change(&test, document, values(vec![(state, "b".into())])).await;
        assert_eq!(find("custom_fields:two").await, [document]);
        assert!(find(&format!("custom_fields:{document}")).await.is_empty());
        test.archive.delete::<CustomField>(system, state).await.unwrap();
        assert!(find("custom_fields:two").await.is_empty());
    }

    async fn nobody_finds_what_he_cannot_see(test: TestDatabase) {
        let test = Test::new(test).await;
        let rights = ["view_document", "view_correspondent"];
        let (anna, _) = test.user("anna", &rights).await;
        let (bert, _) = test.user("bert", &rights).await;
        let (carl, _) = test.user("carl", &["view_correspondent"]).await;
        let (admin, _) = test.user("admin", &[]).await;
        test.sql(&format!("UPDATE depaper_users SET is_superuser = true WHERE id = {admin}")).await;
        let group = test.group("group", &[]).await;
        let bank = test.archive.create::<Correspondent>(&test.system, named("Secret Bank"), owned_by(Some(anna)));
        let bank = bank.await.unwrap().shown().unwrap().object.label.id;
        let of = |owner, correspondent| NewDocument { owner, correspondent, ..letter(1) };
        let own = of(Some(anna), Some(bank)).insert(&test.database).await;
        let common = of(None, Some(bank)).insert(&test.database).await;
        let folder = tempfile::tempdir().unwrap();
        let server = start(&test, folder.path(), ENGLISH);
        let find = async |user, text: &str| {
            let actor = test.actor(user).await;
            server.find(&actor, &query(text)).await
        };
        assert_eq!(find(admin, "pelican").await, [common, own]);
        assert_eq!(find(anna, "pelican").await, [common, own]);
        assert_eq!(find(bert, "pelican").await, [common]);
        let actor = test.actor(carl).await;
        let refused = server.archive.search(&actor, &query("pelican")).await;
        assert!(matches!(refused, Err(Error::Forbidden(_))));

        // The document is visible, but not the name of its correspondent.
        assert_eq!(find(anna, "correspondent:secret").await, [common, own]);
        assert!(find(bert, "correspondent:secret").await.is_empty());
        assert!(find(bert, "secret").await.is_empty());
        assert!(find(bert, "correspondent:*").await.is_empty());

        // Rights count at the moment of the search, without a new entry.
        let sharing = SharingInput {
            grants: Some(input(&grants(holders(&[], &[group]), holders(&[], &[])))),
            ..Default::default()
        };
        let opened = test.archive.open::<Document>(&test.system, own).await.unwrap();
        opened.change(&DocumentInput::default(), &sharing, Default::default()).await.unwrap();
        assert_eq!(find(bert, "pelican").await, [common]);
        test.join(bert, &[group]).await;
        assert_eq!(find(bert, "pelican").await, [common, own]);
        test.sql(&format!("DELETE FROM depaper_user_groups WHERE user_id = {bert}")).await;
        assert_eq!(find(bert, "pelican").await, [common]);
        for users in [&[bert][..], &[]] {
            let sharing = SharingInput {
                grants: Some(input(&grants(holders(users, &[]), holders(&[], &[])))),
                ..Default::default()
            };
            let opened = test.archive.open::<Document>(&test.system, own).await.unwrap();
            opened.change(&DocumentInput::default(), &sharing, Default::default()).await.unwrap();
            let expected = if users.is_empty() { vec![common] } else { vec![common, own] };
            assert_eq!(find(bert, "pelican").await, expected);
        }
        test.sql(&format!("UPDATE depaper_documents SET owner_id = {bert} WHERE id = {own}")).await;
        assert_eq!(find(bert, "pelican").await, [common, own]);
        assert_eq!(find(anna, "pelican").await, [common]);
    }

    /// The server stops between the change and the index.
    async fn a_change_without_a_server_is_found_later(test: TestDatabase) {
        let test = Test::new(test).await;
        let folder = tempfile::tempdir().unwrap();
        let ids = [letter(1).insert(&test.database).await, letter(2).insert(&test.database).await];
        let server = start(&test, folder.path(), ENGLISH);
        server.ready().await;
        drop(server);
        let index = indexes(folder.path());
        change(&test, ids[0], title("zork")).await;
        test.archive.move_to_trash(&test.system, ids[1]).await.unwrap();
        let new = letter(3).insert(&test.database).await;
        let server = start(&test, folder.path(), ENGLISH);
        assert_eq!(server.find(&test.system, &query("zork")).await, [ids[0]]);
        assert_eq!(server.find(&test.system, &query("pelican")).await, [new, ids[0]]);
        // It was a repair and not a new index.
        assert_eq!(indexes(folder.path()), index);
    }

    /// A removed document has no words in the files of the index. The engine
    /// has a file with marks for each part of the index with entries that are
    /// gone but still there.
    async fn the_index_forgets_a_removed_document(test: TestDatabase) {
        let test = Test::new(test).await;
        let folder = tempfile::tempdir().unwrap();
        copy(&test, letter(1).insert(&test.database).await, 60).await;
        // This version was the newest one for some time.
        let version = letter(2).file.insert_version(&test.database, 8).await;
        let marks = || {
            let files = indexes(folder.path()).into_iter();
            let files = files.flat_map(|index| fs::read_dir(index).unwrap());
            let names = files.map(|file| file.unwrap().file_name().into_string().unwrap());
            names.filter(|name| name.ends_with(".del")).count()
        };
        let server = start(&test, folder.path(), ENGLISH);
        server.ready().await;
        assert_eq!(marks(), 0);
        test.archive.move_to_trash(&test.system, 7).await.unwrap();
        test.sql("UPDATE depaper_documents SET current_file_id = 8 WHERE id = 8").await;
        test.sql(&format!(
            "UPDATE depaper_document_files SET deleted_at = 5 WHERE id = {version}"
        )).await;
        mark(&test, 8).await;
        assert_eq!(server.find(&test.system, &query("pelican")).await.len(), 59);
        assert_ne!(marks(), 0);

        // The comparison of all documents finds out that something is gone. A
        // server makes one at its start and every five minutes.
        let trash = Files::new().trash(&test.archive);
        let next = async |server: Server| {
            drop(server);
            let server = start(&test, folder.path(), ENGLISH);
            let begin = Instant::now();
            while marks() != 0 {
                assert!(begin.elapsed() < LONGEST, "{} marks", marks());
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            assert_eq!(server.find(&test.system, &query("pelican")).await.len(), 59);
            server
        };
        trash.empty(&test.system, Some(&[7])).await.unwrap();
        let server = next(server).await;
        change(&test, 9, title("other")).await;
        assert_eq!(server.find(&test.system, &query("other")).await, [9]);
        assert_ne!(marks(), 0);
        trash.empty(&test.system, Some(&[version])).await.unwrap();
        next(server).await;
    }

    async fn two_servers_have_an_index_each(test: TestDatabase) {
        let test = Test::new(test).await;
        let folders = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
        let id = letter(1).insert(&test.database).await;
        let servers = folders.each_ref().map(|folder| start(&test, folder.path(), ENGLISH));
        for round in 0..5 {
            change(&test, id, title(&format!("zork{round}"))).await;
            for server in &servers {
                let found = server.find(&test.system, &query(&format!("zork{round}"))).await;
                assert_eq!(found, [id], "{round}");
            }
        }
    }

    async fn two_servers_share_a_folder(test: TestDatabase) {
        let test = Test::new(test).await;
        let folder = tempfile::tempdir().unwrap();
        let id = letter(1).insert(&test.database).await;
        let first = start(&test, folder.path(), ENGLISH);
        first.ready().await;
        let second = start(&test, folder.path(), ENGLISH);
        for round in 0..5 {
            change(&test, id, title(&format!("zork{round}"))).await;
            for server in [&first, &second] {
                let found = server.find(&test.system, &query(&format!("zork{round}"))).await;
                assert_eq!(found, [id], "{round}");
            }
        }
        assert_eq!(indexes(folder.path()).len(), 1);
    }

    /// More documents than one step reads, and a stop in the middle.
    async fn a_build_goes_on_after_a_stop(test: TestDatabase) {
        let test = Test::new(test).await;
        let folder = tempfile::tempdir().unwrap();
        let count = 1500;
        copy(&test, letter(1).insert(&test.database).await, count).await;
        for pause in [1, 30, 100, 200] {
            let server = start(&test, folder.path(), ENGLISH);
            tokio::time::sleep(Duration::from_millis(pause)).await;
            let result = server.search(&test.system, &query("pelican")).await;
            let (found, _) = server.list(&test.system, &result, SearchOrder::BestFirst).await;
            assert!(found.len() == count || result.warning.is_some(), "{}", found.len());
        }
        let server = start(&test, folder.path(), ENGLISH);
        server.ready().await;
        assert_eq!(server.find(&test.system, &query("*:*")).await.len(), count);
    }

    async fn many_changes_at_once_get_into_the_index(test: TestDatabase) {
        let test = Test::new(test).await;
        let folder = tempfile::tempdir().unwrap();
        let tag = test.tag("tag", None).await;
        let id = NewDocument { tags: vec![tag], ..letter(1) }.insert(&test.database).await;
        let count = 2500;
        copy(&test, id, count).await;
        test.sql(&format!(
            "INSERT INTO depaper_document_tags (document_id, tag_id) \
             SELECT id, {tag} FROM depaper_documents WHERE id <> {id}"
        )).await;
        let server = start(&test, folder.path(), ENGLISH);
        server.ready().await;
        for line in [
            "there is no search index, so Depaper builds a new one",
            "2500 of 2500 documents need a new entry",
            "the search index is complete, with 2500 documents",
        ] {
            assert_eq!(server.log.lines(line).len(), 1, "{line}");
        }
        let parent = test.tag("upper", None).await;
        let input = TagInput { parent_id: Some(Some(parent)), ..Default::default() };
        test.change::<Tag>(tag, input).await;
        assert_eq!(server.find(&test.system, &query("tag:upper")).await.len(), count);
        // One change in the middle of another large one.
        test.sql("UPDATE depaper_search_stamps SET stamp = stamp + 1").await;
        change(&test, id, title("zork")).await;
        assert_eq!(server.find(&test.system, &query("zork")).await, [id]);
    }

    async fn a_command_builds_the_index_beside_the_server(test: TestDatabase) {
        let test = Test::new(test).await;
        let folder = tempfile::tempdir().unwrap();
        let id = letter(1).insert(&test.database).await;
        copy(&test, id, 700).await;
        let server = start(&test, folder.path(), ENGLISH);
        server.ready().await;
        let old = indexes(folder.path());

        let command = archive(&test, folder.path(), ENGLISH);
        let mut progress = Vec::new();
        let build = command.rebuild_search_index(32 << 20, |left, all| progress.push((left, all)));
        let changes = async {
            for round in 0..20 {
                change(&test, id, title(&format!("zork{round}"))).await;
                let found = server.find(&test.system, &query(&format!("zork{round}"))).await;
                assert_eq!(found, [id], "{round}");
            }
        };
        let (rebuild, ()) = tokio::join!(build, changes);
        let rebuild = rebuild.unwrap();
        assert_eq!(rebuild.documents, 700);
        assert!(rebuild.written >= 700);
        assert_eq!(progress[0], (0, 700));
        assert_eq!(server.find(&test.system, &query("zork19")).await, [id]);
        assert!(server.find(&test.system, &query("zork18")).await.is_empty());
        assert_ne!(indexes(folder.path()), old);

        change(&test, id, title("last")).await;
        assert_eq!(server.find(&test.system, &query("last")).await, [id]);
        assert_eq!(indexes(folder.path()).len(), 1);
        drop(server);
        let repair = command.repair_search_index(|_, _| {}).await.unwrap();
        assert_eq!(repair, Rebuild { documents: 700, written: 0 });
    }

    /// Every change gets a higher stamp, also when several ones happen at once
    /// or the clock goes back.
    async fn a_stamp_only_grows(test: TestDatabase) {
        let test = Test::new(test).await;
        let id = letter(1).insert(&test.database).await;
        let stamp = async || {
            let stamp = Query::select()
                .column(Alias::new("stamp"))
                .from(Alias::new("depaper_search_stamps"))
                .take();
            let mut connection = test.database.connection().await.unwrap();
            connection.fetch_one::<(i64,)>(&stamp).await.unwrap().0
        };
        mark(&test, id).await;
        let first = stamp().await;
        mark(&test, id).await;
        assert!(stamp().await > first);
        let future = first + 3_600_000_000;
        test.sql(&format!("UPDATE depaper_search_stamps SET stamp = {future}")).await;
        let marks: Vec<_> = (0..8).map(|_| mark(&test, id)).collect();
        for mark in marks {
            mark.await;
        }
        assert_eq!(stamp().await, future + 8);
    }
}

/// Copies a document until there are `count` of them.
async fn copy(test: &Test, id: i64, count: usize) {
    let last = id + i64::try_from(count).unwrap() - 1;
    test.sql(&format!(
        "UPDATE depaper_installation SET last_document_id = {last}"
    ))
    .await;
    // MariaDB counts only to 1000.
    let numbers = "WITH RECURSIVE digits (d) AS (SELECT 0 UNION ALL SELECT d + 1 FROM digits \
                   WHERE d < 99), numbers (n) AS (SELECT one.d * 100 + other.d FROM digits one \
                   CROSS JOIN digits other)";
    let sum = |name: &str| format!("{name} + n");
    for (table, columns) in [
        (
            "depaper_documents",
            "id, title, title_fold, title_sort, created, added_at, modified_at, current_file_id, \
             last_version_number",
        ),
        (
            "depaper_document_files",
            "id, document_id, version_number, added_at, mime_type, checksum",
        ),
        ("depaper_document_texts", "file_id, content, content_fold"),
    ] {
        let values = columns
            .replace("current_file_id", "current_file")
            .replace("file_id", &sum("file_id"))
            .replace("document_id", &sum("document_id"))
            .replace("current_file", &sum("current_file_id"));
        let values = match values.strip_prefix("id,") {
            Some(others) => format!("{},{others}", sum("id")),
            None => values,
        };
        let key = if table.ends_with("texts") {
            "file_id"
        } else {
            "id"
        };
        // MariaDB wants the common table behind INSERT.
        test.sql(&format!(
            "INSERT INTO {table} ({columns}) {numbers} SELECT {values} FROM {table}, numbers \
             WHERE {key} = {id} AND n BETWEEN 1 AND {count} - 1"
        ))
        .await;
    }
}

#[tokio::test]
async fn a_result_has_scores_and_passages() {
    let test = Test::new(TestDatabase::create(depaper_database::System::Sqlite).await).await;
    let document = |title: &str, text: &str| NewDocument {
        file: NewFile {
            text: text.into(),
            ..Default::default()
        },
        ..NewDocument::titled(title)
    };
    let one = document("Letter", "A <b>pelican</b> & a zebra");
    let one = one.insert(&test.database).await;
    let two = document("Pelican", "Something else")
        .insert(&test.database)
        .await;
    document("Other", "nothing").insert(&test.database).await;
    let mut connection = test.database.connection().await.unwrap();
    insert(
        &mut connection,
        "depaper_notes",
        [
            ("document_id", one.into()),
            ("created_at", 1.into()),
            ("format", "plain".into()),
            ("content", "The zebra is <striped>".into()),
        ],
    )
    .await;
    drop(connection);
    let folder = tempfile::tempdir().unwrap();
    let server = start(&test, folder.path(), ENGLISH);
    let system = &test.system;

    let result = server.whole(system, &words("pelican")).await;
    let (ids, hits) = server.list(system, &result, SearchOrder::BestFirst).await;
    assert_eq!(ids, [two, one]);
    let passage = "A &lt;b&gt;<b>pelican</b>&lt;/b&gt; &amp; a zebra";
    let expected = [(1.0, 1, ""), (0.5, 2, passage)];
    let found: Vec<_> = hits
        .iter()
        .map(|hit| (hit.score, hit.rank, &*hit.content))
        .collect();
    assert_eq!(found, expected);
    assert!(hits.iter().all(|hit| hit.notes.is_none()));
    let (ids, _) = server.list(system, &result, SearchOrder::WorstFirst).await;
    assert_eq!(ids, [one, two]);
    let (ids, hits) = server.list(system, &result, SearchOrder::Usual).await;
    assert_eq!(
        (ids, hits[0].score, hits[1].score),
        (vec![one, two], 0.5, 1.0)
    );

    let result = server
        .whole(system, &query("zebra OR notes:zebra OR title:pelican"))
        .await;
    let (_, hits) = server.list(system, &result, SearchOrder::Usual).await;
    let notes = "The <b>zebra</b> is &lt;striped&gt;";
    assert_eq!(hits[0].notes.as_deref(), Some(notes));
    assert_eq!(hits[1].notes, None);
    let (reader, _) = test.user("reader", &["view_document"]).await;
    let reader = test.actor(reader).await;
    let result = server.whole(&reader, &query("zebra OR notes:zebra")).await;
    let (ids, hits) = server.list(&reader, &result, SearchOrder::BestFirst).await;
    assert_eq!((ids, hits[0].notes.as_deref()), (vec![one], None));
    assert!(server.find(&reader, &query("notes:zebra")).await.is_empty());

    for (text, message) in [
        (query("created:["), "created"),
        (query(&"a".repeat(4097)), "4096"),
        (words(&"a".repeat(4097)), "4096"),
    ] {
        let Err(Error::Invalid(problems)) = server.archive.search(system, &text).await else {
            panic!("{message}");
        };
        let problems: Vec<_> = problems.into_iter().collect();
        assert_eq!(problems[0].field, "query");
        assert!(
            problems[0].message.to_string().contains(message),
            "{problems:?}"
        );
    }
    server.search(system, &words(&"a".repeat(4096))).await;
}

/// Opens an archive with documents, and an index that is ready.
async fn ready(count: usize) -> (Test, tempfile::TempDir, Server) {
    let test = Test::new(TestDatabase::create(depaper_database::System::Sqlite).await).await;
    let folder = tempfile::tempdir().unwrap();
    copy(&test, letter(1).insert(&test.database).await, count).await;
    let server = start(&test, folder.path(), ENGLISH);
    server.ready().await;
    (test, folder, server)
}

// An older database can disagree with an otherwise healthy index even
// before the next full comparison. Neither part of the stamp is optional.
#[tokio::test]
async fn a_single_suggestion_still_needs_a_current_document() {
    let test = Test::new(TestDatabase::create(depaper_database::System::Sqlite).await).await;
    let folder = tempfile::tempdir().unwrap();
    letter(1).insert(&test.database).await;
    test.sql("UPDATE depaper_documents SET modified_at = 17")
        .await;
    test.sql("INSERT OR REPLACE INTO depaper_search_stamps (document_id, stamp) VALUES (1, 23)")
        .await;
    let server = start(&test, folder.path(), ENGLISH);
    server.ready().await;
    server.keeper.abort();
    let complete = || server.archive.complete_words(&test.system, "peli", 1);
    assert_eq!(complete().await.unwrap(), ["pelican"]);
    assert!(
        server
            .archive
            .complete_words(&test.system, "peli", 0)
            .await
            .unwrap()
            .is_empty()
    );
    test.sql("UPDATE depaper_search_stamps SET stamp = 22")
        .await;
    assert!(complete().await.unwrap().is_empty());
    test.sql("UPDATE depaper_search_stamps SET stamp = 23")
        .await;
    test.sql("UPDATE depaper_documents SET modified_at = 16")
        .await;
    assert!(complete().await.unwrap().is_empty());
    test.sql("UPDATE depaper_documents SET modified_at = 17, deleted_at = 19")
        .await;
    assert!(complete().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_lost_folder_comes_back() {
    let (test, folder, server) = ready(50).await;
    Log::start();
    fs::remove_dir_all(folder.path()).unwrap();
    change(&test, 1, title("zork")).await;
    let result = server.search(&test.system, &query("zork")).await;
    let (found, _) = server.list(&test.system, &result, SearchOrder::Usual).await;
    assert!(result.warning.is_some() || found == [1]);
    server.ready().await;
    assert_eq!(server.find(&test.system, &query("zork")).await, [1]);
    assert_eq!(server.find(&test.system, &query("pelican")).await.len(), 50);
    let lines = server
        .log
        .lines("there is no search index, so Depaper builds a new one");
    assert_eq!(lines.len(), 1);
    drop(server);
    let server = start(&test, folder.path(), ENGLISH);
    assert_eq!(server.find(&test.system, &query("pelican")).await.len(), 50);
}

#[tokio::test]
async fn a_damaged_index_is_built_again() {
    for is_missing in [false, true] {
        let (test, folder, server) = ready(50).await;
        drop(server);
        let index = &indexes(folder.path())[0];
        let files = fs::read_dir(index)
            .unwrap()
            .map(|file| file.unwrap().path());
        let words = files
            .filter(|file| file.extension().is_some_and(|name| name == "term"))
            .collect::<Vec<_>>();
        for file in &words {
            let mut content = fs::read(file).unwrap();
            let middle = content.len() / 2;
            content[middle] ^= 0xff;
            fs::remove_file(file).unwrap();
            if !is_missing {
                fs::write(file, content).unwrap();
            }
        }
        let server = start(&test, folder.path(), ENGLISH);
        server.ready().await;
        assert_eq!(server.find(&test.system, &query("pelican")).await.len(), 50);
        for line in [
            "so Depaper builds a new one",
            "the search index is complete, with 50 documents",
        ] {
            assert_eq!(server.log.lines(line).len(), 1, "{is_missing}: {line}");
        }
        assert_eq!(indexes(folder.path()).len(), 1);
    }
}

#[tokio::test]
async fn another_language_gets_a_new_index() {
    let (test, folder, server) = ready(3).await;
    change(&test, 1, title("Rechnungen")).await;
    assert!(
        server
            .find(&test.system, &query("rechnung"))
            .await
            .is_empty()
    );
    drop(server);
    let server = start(&test, folder.path(), Some(Language::German));
    assert_eq!(server.find(&test.system, &query("rechnung")).await, [1]);
    let line = "the search index is for english and not for german, so Depaper builds a new one";
    assert_eq!(server.log.lines(line).len(), 1);
}

/// Another start of the takeover writes other documents with the same IDs.
#[tokio::test]
async fn another_archive_gets_a_new_index() {
    let (test, folder, server) = ready(3).await;
    drop(server);
    test.sql("UPDATE depaper_installation SET takeover_finished_at = 5")
        .await;
    test.sql("UPDATE depaper_document_texts SET content = 'walrus'")
        .await;
    let server = start(&test, folder.path(), ENGLISH);
    assert_eq!(server.find(&test.system, &query("walrus")).await.len(), 3);
}

/// An old copy of the database takes the place of the new one.
#[tokio::test]
async fn an_older_database_is_noticed() {
    let (test, folder, server) = ready(3).await;
    change(&test, 1, title("old")).await;
    assert_eq!(server.find(&test.system, &query("old")).await, [1]);
    test.sql("CREATE TABLE copied AS SELECT * FROM depaper_search_stamps")
        .await;
    change(&test, 1, title("new")).await;
    change(&test, 2, title("new")).await;
    assert_eq!(server.find(&test.system, &query("new")).await, [2, 1]);
    drop(server);
    test.sql("UPDATE depaper_documents SET title = 'old' WHERE id = 1")
        .await;
    test.sql("UPDATE depaper_documents SET title = 'Letter', modified_at = added_at WHERE id = 2")
        .await;
    test.sql("DELETE FROM depaper_search_stamps").await;
    test.sql("INSERT INTO depaper_search_stamps SELECT * FROM copied")
        .await;
    let server = start(&test, folder.path(), ENGLISH);
    assert!(server.find(&test.system, &query("new")).await.is_empty());
    assert_eq!(server.find(&test.system, &query("old")).await, [1]);
}

/// A file stands where the folder should be, like a disk that is full or not
/// there.
#[tokio::test]
async fn a_problem_with_the_disk_does_not_stop_the_archive() {
    let test = Test::new(TestDatabase::create(depaper_database::System::Sqlite).await).await;
    let id = letter(1).insert(&test.database).await;
    let place = tempfile::tempdir().unwrap();
    let folder = place.path().join("search");
    fs::write(&folder, "in the way").unwrap();
    let server = start(&test, &folder, ENGLISH);
    while server.status() != SearchStatus::Failed {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    change(&test, id, title("zork")).await;
    let result = server.search(&test.system, &query("zork")).await;
    assert!(result.warning.unwrap().to_string().contains("problem"));
    let state = server.archive.search_index().unwrap().state();
    // The reason can name the folder or the server of the database, so only the log has it.
    assert_eq!(state.message, Some(Text::StatusIndexFails));
    // The server has tried it twice by now.
    for line in ["so Depaper builds a new one", "is not in step: "] {
        assert_eq!(server.log.lines(line).len(), 1, "{line}");
    }
    fs::remove_file(&folder).unwrap();
    server.ready().await;
    assert_eq!(server.find(&test.system, &query("zork")).await, [id]);
    assert_eq!(server.log.lines("the search index works again").len(), 1);
}

/// One server writes many entries, and the other one waits for it.
#[tokio::test]
async fn two_servers_write_one_line_about_the_same_work() {
    let (test, folder, server) = ready(1).await;
    drop(server);
    copy(&test, 1, 5000).await;
    // Both write into the same log, and it begins with the second one.
    let first = start(&test, folder.path(), ENGLISH);
    let second = start(&test, folder.path(), ENGLISH);
    first.ready().await;
    second.ready().await;
    for server in [&first, &second] {
        let found = server.find(&test.system, &query("pelican")).await;
        assert_eq!(found.len(), 5000);
    }
    for line in ["need a new entry", "the search index is complete"] {
        assert_eq!(second.log.lines(line).len(), 1, "{line}");
    }
}

#[tokio::test]
async fn an_archive_without_an_index_says_so() {
    let test = Test::new(TestDatabase::create(depaper_database::System::Sqlite).await).await;
    test.archive.keep_search_index().await;
    let result = test.archive.search(&test.system, &query("a")).await;
    assert!(matches!(result, Err(Error::NoSearch)));
}
