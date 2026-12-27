//! The server learns from the documents, and new ones get their labels.
//!
//! `crates/learning` has the tests for the quality of the answers.

#[path = "../../../crates/core/tests/common/mod.rs"]
mod common;
#[path = "../../../crates/core/tests/common/files.rs"]
mod files;
mod importer;

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use common::documents::{NewDocument, NewFile};
use common::{Test, TestDatabase, named, owned_by};
use depaper_core::{
    Actor, AutomaticMatching, Correspondent, Document, DocumentType, Error, ImportValues,
    LabelInput, Language, MatchAlgorithm, SearchIndex, SearchStatus, StoragePath, StoragePathInput,
    Tag, TagInput, Trained, Trigger,
};
use files::Files;
use importer::{Importer, Working};

/// Four topics with their words.
const TOPICS: [(&str, &str); 4] = [
    (
        "Power",
        "electricity meter kilowatt hours consumption grid tariff",
    ),
    (
        "Dentist",
        "tooth filling treatment patient gum dental cleaning",
    ),
    ("Garage", "engine brake tire oil inspection vehicle mileage"),
    (
        "Bank",
        "account balance interest transfer statement credit card",
    ),
];

/// A text about a topic. Each one has other words of it, and a sentence that all have.
fn text(topic: usize, number: usize) -> String {
    let words: Vec<_> = TOPICS[topic].1.split(' ').collect();
    let some = (0..5).map(|place| words[(number + place * (1 + number % 3)) % words.len()]);
    let some = some.collect::<Vec<_>>().join(" ");
    format!("Dear customer, letter {number} of this year: {some}. Kind regards")
}

fn automatic(name: &str) -> LabelInput {
    LabelInput {
        match_algorithm: Some(MatchAlgorithm::Automatic),
        ..named(name)
    }
}

fn automatic_tag(name: &str) -> TagInput {
    TagInput {
        label: automatic(name),
        ..Default::default()
    }
}

/// An archive that can learn.
struct Learner {
    importer: Importer,
    files: Files,
    key: String,
}

impl Learner {
    async fn new(database: TestDatabase) -> Self {
        let importer = Importer::new(database).await;
        let mut learner = Self {
            files: Files::with_media(&importer.path("media")),
            importer,
            key: uuid::Uuid::new_v4().to_string(),
        };
        learner.set(0.3, 256 << 20);
        // This tells the archive which program tries the template of a storage path.
        learner.importer.start().await.stop().await;
        learner
    }

    /// The limit for the confidence, and for the memory of the training.
    fn set(&mut self, limit: f32, memory: u64) {
        let program = env!("CARGO_BIN_EXE_depaper").into();
        let language = Language::named("en");
        let automatic = AutomaticMatching::new(self.folder(), limit, language, program, memory);
        let archive = self.importer.test.archive.clone();
        self.importer.test.archive = archive.with_secret_key(&self.key).with_automatic(automatic);
    }

    fn test(&self) -> &Test {
        &self.importer.test
    }

    fn folder(&self) -> PathBuf {
        self.importer.path("data").join("models")
    }

    fn files(&self) -> Vec<PathBuf> {
        let files = fs::read_dir(self.folder()).unwrap();
        files.map(|file| file.unwrap().path()).collect()
    }

    /// The file of an archive where everybody sees everything.
    fn file(&self) -> PathBuf {
        let [file] = &self.files()[..] else {
            panic!("{:?}", self.files())
        };
        file.clone()
    }

    /// What the models have learned, without what each file says about its documents.
    fn models(&self) -> BTreeSet<Vec<u8>> {
        let model = |file| {
            // The head, the signature, the time, the last document and two checksums. Then
            // come the labels, with nine bytes for each one.
            let rest = fs::read(file).unwrap().split_off(14 + 32 + 8 + 8 + 32 + 32);
            let (labels, rest) = rest.split_first_chunk().unwrap();
            let labels = usize::try_from(u64::from_le_bytes(*labels)).unwrap();
            rest[labels * 9..].to_vec()
        };
        self.files().into_iter().map(model).collect()
    }

    /// What tells a new file from the old one.
    fn state(&self) -> (u64, i64, Vec<u8>) {
        let file = fs::metadata(self.file()).unwrap();
        (
            file.ino(),
            file.mtime_nsec(),
            fs::read(self.file()).unwrap(),
        )
    }

    async fn learn(&self) -> Trained {
        self.test().archive.learn_labels(|_| ()).await.unwrap()
    }

    async fn insert(&self, document: NewDocument, text: String) -> i64 {
        let file = NewFile {
            text,
            ..Default::default()
        };
        let database = &self.test().database;
        let id = NewDocument { file, ..document }.insert(database).await;
        // Without its files, the archive takes no new ones.
        self.files.give(database, id, &format!("{id}.pdf")).await;
        id
    }

    /// The IDs of a correspondent, a type, a path and a tag for each topic, each with eight
    /// documents.
    async fn topics(&self) -> [[i64; 4]; 4] {
        let test = self.test();
        let mut all = [[0; 4]; 4];
        for (topic, (name, _)) in TOPICS.into_iter().enumerate() {
            let path = StoragePathInput {
                label: automatic(name),
                path: Some(format!("{name}/{{{{ title }}}}")),
            };
            let ids = [
                test.create::<Correspondent>(automatic(name))
                    .await
                    .object
                    .label
                    .id,
                test.create::<DocumentType>(automatic(name))
                    .await
                    .object
                    .label
                    .id,
                test.create::<StoragePath>(path).await.object.label.id,
                test.create::<Tag>(automatic_tag(name))
                    .await
                    .object
                    .label
                    .id,
            ];
            for number in 0..8 {
                let document = NewDocument {
                    correspondent: Some(ids[0]),
                    document_type: Some(ids[1]),
                    storage_path: Some(ids[2]),
                    tags: vec![ids[3]],
                    ..Default::default()
                };
                self.insert(document, text(topic, number)).await;
            }
            all[topic] = ids;
        }
        all
    }

    async fn users<const COUNT: usize>(&self, names: [&str; COUNT]) -> [i64; COUNT] {
        let mut users = [0; COUNT];
        for (place, name) in users.iter_mut().zip(names) {
            let permissions = ["add_document", "view_document", "view_correspondent"];
            *place = self.test().user(name, &permissions).await.0;
        }
        users
    }

    /// A correspondent that only this user sees.
    async fn sender(&self, name: &str, owner: i64) -> i64 {
        let Test {
            archive, system, ..
        } = self.test();
        let sharing = owned_by(Some(owner));
        let created = archive.create::<Correspondent>(system, automatic(name), sharing);
        created.await.unwrap().shown().unwrap().object.label.id
    }

    async fn import(&self, working: &Working, text: &str, owner: Option<i64>) -> Document {
        let system = Actor::system();
        let values = ImportValues {
            owner_id: owner,
            ..Default::default()
        };
        let task = working
            .upload(&system, "a.txt", text.as_bytes(), values)
            .await;
        let record = self.importer.end_of(&task.unwrap()).await;
        assert_eq!(record.status, "success", "{record:?}");
        let id = record.result["document_id"].as_i64().unwrap();
        self.importer.document(&system, id).await
    }
}

/// The correspondent, the type, the path and the tags.
fn labels(document: &Document) -> ([Option<i64>; 3], &[i64]) {
    let single = [
        document.correspondent_id,
        document.document_type_id,
        document.storage_path_id,
    ];
    (single, &document.tags)
}

fn of(owner: i64, correspondent: Option<i64>) -> NewDocument {
    NewDocument {
        owner: Some(owner),
        correspondent,
        ..Default::default()
    }
}

const NOTHING: ([Option<i64>; 3], &[i64]) = ([None; 3], &[]);

on_every_system! {
    async fn new_documents_get_the_labels_of_their_topic(database: TestDatabase) {
        let mut learner = Learner::new(database).await;
        let topics = learner.topics().await;
        // Nobody has used this one, so nothing is known about it.
        learner.test().create::<Tag>(automatic_tag("Unused")).await;
        // The training does not learn a label with another algorithm.
        learner.test().tag("By hand", None).await;
        // Without a model, an import works as usual.
        let working = learner.importer.start().await;
        let document = learner.import(&working, &text(0, 90), None).await;
        assert_eq!(labels(&document), NOTHING);
        // It has no label now, but it looks like the others. The archive has made it so.
        learner.test().sql("UPDATE depaper_documents SET deleted_at = 1 WHERE id > 32").await;

        assert_eq!(learner.learn().await, Trained::Learned { models: 1, documents: 32, labels: 17 });
        let file = fs::metadata(learner.file()).unwrap();
        assert_eq!(file.permissions().mode() & 0o777, 0o600);
        let folder = fs::metadata(learner.folder()).unwrap();
        assert_eq!(folder.permissions().mode() & 0o777, 0o700);
        for number in 0..12 {
            let topic = number % 4;
            let document = learner.import(&working, &text(topic, 20 + number), None).await;
            let [correspondent, kind, path, tag] = topics[topic];
            let expected = ([Some(correspondent), Some(kind), Some(path)], &[tag][..]);
            assert_eq!(labels(&document), expected, "{number}");
        }
        // Nothing in the archive looks like this.
        let other = "Zebra quilt waltz: a violin sonata by moonlight";
        let document = learner.import(&working, other, None).await;
        assert_eq!(labels(&document), NOTHING);
        // A suggestion asks the same model, also for a document that is there already.
        let old = learner.insert(NewDocument::default(), text(1, 40)).await;
        let found = working.imports.suggestions(&Actor::system(), old).await.unwrap();
        let [correspondent, kind, path, tag] = topics[1];
        assert_eq!(found.correspondents, [correspondent]);
        assert_eq!(found.document_types, [kind]);
        assert_eq!(found.storage_paths, [path]);
        assert_eq!(found.tags, [tag]);
        // What the sender has chosen stays.
        let values = ImportValues { correspondent_id: Some(topics[1][0]), ..Default::default() };
        let system = Actor::system();
        let task = working.upload(&system, "b.txt", text(2, 77).as_bytes(), values).await;
        let record = learner.importer.end_of(&task.unwrap()).await;
        let id = record.result["document_id"].as_i64().unwrap();
        let document = learner.importer.document(&system, id).await;
        assert_eq!(document.correspondent_id, Some(topics[1][0]));
        assert_eq!(document.document_type_id, Some(topics[2][1]));
        working.stop().await;

        // No model is ever that certain. The limit does not count for tags.
        learner.set(0.999_999, 256 << 20);
        let working = learner.importer.start().await;
        let document = learner.import(&working, &text(3, 50), None).await;
        assert_eq!(labels(&document), ([None; 3], &[topics[3][3]][..]));
        working.stop().await;
    }

    async fn a_document_without_a_label_is_an_example_too(database: TestDatabase) {
        let learner = Learner::new(database).await;
        let test = learner.test();
        let company = test.create::<Correspondent>(automatic("Company")).await.object.label.id;
        let first = "Example Company, invoice for the electricity in May";
        let second = "A recipe for soup with leek and potatoes";
        let document = NewDocument { correspondent: Some(company), ..Default::default() };
        learner.insert(document, first.into()).await;
        learner.insert(NewDocument::default(), second.into()).await;
        assert_eq!(learner.learn().await, Trained::Learned { models: 1, documents: 2, labels: 1 });
        let working = learner.importer.start().await;
        for (text, expected) in [(first, Some(company)), (second, None)] {
            let document = learner.import(&working, &format!("{text}!"), None).await;
            assert_eq!(document.correspondent_id, expected, "{text}");
        }
        working.stop().await;
    }

    async fn a_training_writes_only_when_something_is_new(database: TestDatabase) {
        let learner = Learner::new(database).await;
        assert_eq!(learner.learn().await, Trained::NoLabels { had_model: false });
        let topics = learner.topics().await;
        let test = learner.test();
        assert!(matches!(learner.learn().await, Trained::Learned { .. }));
        let first = learner.state();
        assert_eq!(learner.learn().await, Trained::Unchanged);
        assert_eq!(learner.state(), first);

        // An assignment, a text, a name of a twin and an inbox tag change what there is to
        // learn. A label with another algorithm does not.
        test.tag("Other", None).await;
        assert_eq!(learner.learn().await, Trained::Unchanged);
        let tag = topics[0][3];
        test.sql(&format!("DELETE FROM depaper_document_tags WHERE document_id = 1 AND tag_id = {tag}")).await;
        assert_eq!(learner.learn().await, Trained::Learned { models: 1, documents: 32, labels: 16 });
        let inbox = test.create::<Tag>(TagInput { is_inbox_tag: Some(true), ..automatic_tag("Inbox") }).await;
        let inbox = inbox.object.label.id;
        test.sql(&format!("INSERT INTO depaper_document_tags (document_id, tag_id) VALUES (2, {inbox})")).await;
        assert_eq!(learner.learn().await, Trained::Learned { models: 1, documents: 31, labels: 17 });
        let before = learner.state();

        // Nobody has checked any document. The old model stays.
        test.sql(&format!(
            "INSERT INTO depaper_document_tags (document_id, tag_id) \
             SELECT id, {inbox} FROM depaper_documents WHERE id <> 2"
        )).await;
        let error = test.archive.learn_labels(|_| ()).await.unwrap_err();
        assert!(matches!(error, Error::NothingToLearn), "{error}");
        assert_eq!(learner.state(), before);

        // Nothing uses the automatic matching anymore, so the model has to go.
        for table in ["correspondents", "document_types", "storage_paths", "tags"] {
            test.sql(&format!("UPDATE depaper_{table} SET match_algorithm = 0")).await;
        }
        assert_eq!(learner.learn().await, Trained::NoLabels { had_model: true });
        assert_eq!(learner.files(), [""; 0].map(PathBuf::from));
    }

    async fn the_schedule_adds_only_a_training_with_work(database: TestDatabase) {
        let learner = Learner::new(database).await;
        let test = learner.test();
        let plan = async || {
            let is_added = test.archive.plan_training(Trigger::Scheduled).await.unwrap();
            let tasks = learner.importer.records().await;
            let is_there = tasks.iter().any(|(_, task)| task.status == "pending");
            assert_eq!(is_added, is_there, "{tasks:?}");
            // As if the training had run.
            test.sql("DELETE FROM depaper_tasks").await;
            is_added
        };
        // An empty archive, and one where no label has the rule.
        assert!(!plan().await);
        learner.insert(NewDocument::default(), text(0, 1)).await;
        assert!(!plan().await);
        let topics = learner.topics().await;
        assert!(plan().await);
        // Nobody has compared this index with the documents yet, as after an update of the server.
        let folder = learner.importer.path("data").join("search");
        let index = SearchIndex::new(folder, None, depaper_config::TimeZone::UTC, None);
        let archive = test.archive.clone().with_search(index);
        assert!(!archive.plan_training(Trigger::Scheduled).await.unwrap());
        let keeper = archive.keep_search_index();
        let built = async {
            while archive.search_index().unwrap().state().status != SearchStatus::Complete {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::select! { () = keeper => {}, () = built => {} }
        assert!(archive.plan_training(Trigger::Scheduled).await.unwrap());
        test.sql("DELETE FROM depaper_tasks").await;
        learner.learn().await;
        assert!(!plan().await);
        // A person takes a tag away.
        let of_first = format!("document_id = 2 AND tag_id = {}", topics[0][3]);
        test.sql(&format!("DELETE FROM depaper_document_tags WHERE {of_first}")).await;
        assert!(plan().await);
        // One is enough, also while it runs.
        assert!(test.archive.plan_training(Trigger::Scheduled).await.unwrap());
        for status in ["pending", "started"] {
            test.sql(&format!("UPDATE depaper_tasks SET status = '{status}'")).await;
            assert!(!test.archive.plan_training(Trigger::Scheduled).await.unwrap());
        }
        test.sql("DELETE FROM depaper_tasks").await;
        // Nobody has checked a document yet, so there is nothing to learn from.
        let inbox = TagInput { is_inbox_tag: Some(true), label: named("Inbox"), ..Default::default() };
        let inbox = test.create::<Tag>(inbox).await.object.label.id;
        test.sql(&format!(
            "INSERT INTO depaper_document_tags (document_id, tag_id) SELECT id, {inbox} FROM depaper_documents"
        )).await;
        assert!(!plan().await);
        // The model has to go with the last label.
        for table in ["correspondents", "document_types", "storage_paths", "tags"] {
            test.sql(&format!("UPDATE depaper_{table} SET match_algorithm = 0")).await;
        }
        assert!(plan().await);
        assert_eq!(learner.learn().await, Trained::NoLabels { had_model: true });
        assert!(!plan().await);
    }

    async fn only_a_file_of_this_server_counts(database: TestDatabase) {
        let mut learner = Learner::new(database).await;
        let topics = learner.topics().await;
        learner.learn().await;
        let (file, good) = (learner.file(), learner.state().2);
        let model = learner.models();
        let mut changed = good.clone();
        *changed.last_mut().unwrap() ^= 1;
        for wrong in [&b"something else"[..], &[], &good[..good.len() / 2], &changed] {
            fs::write(&file, wrong).unwrap();
            let working = learner.importer.start().await;
            let document = learner.import(&working, &format!("{}{}", text(0, 9), wrong.len()), None).await;
            assert_eq!(labels(&document), NOTHING);
            working.stop().await;
            learner.test().sql("UPDATE depaper_documents SET deleted_at = 1 WHERE id > 32").await;
            assert!(matches!(learner.learn().await, Trained::Learned { .. }));
            assert!(learner.models() == model);
        }
        // The database is another one now, for example from a backup. The IDs are the same.
        learner.test().sql("UPDATE depaper_documents SET added_at = added_at + 1 WHERE id = 1").await;
        let working = learner.importer.start().await;
        let document = learner.import(&working, &text(0, 8), None).await;
        assert_eq!(labels(&document), NOTHING);
        working.stop().await;
        // With another key, the file has another name, and nobody knows who wrote this one.
        learner.key = uuid::Uuid::new_v4().to_string();
        learner.set(0.3, 256 << 20);
        let working = learner.importer.start().await;
        let document = learner.import(&working, &text(0, 9), None).await;
        assert_eq!(labels(&document), NOTHING);
        fs::remove_file(&file).unwrap();
        assert!(matches!(learner.learn().await, Trained::Learned { .. }));
        let document = learner.import(&working, &text(1, 9), None).await;
        assert_eq!(document.correspondent_id, Some(topics[1][0]));
        working.stop().await;
    }

    async fn each_user_gets_the_own_labels(database: TestDatabase) {
        let learner = Learner::new(database).await;
        let test = learner.test();
        let [ada, ben, closed] = learner.users(["ada", "ben", "closed"]).await;
        // Upper and lower case are the same for a person. The third one belongs only to Ada.
        let powers = [learner.sender("Power", ada).await, learner.sender("POWER", ben).await];
        let garage = learner.sender("Garage", ada).await;
        for number in 0..8 {
            learner.insert(of(ada, Some(powers[0])), text(0, number)).await;
            learner.insert(of(ben, Some(powers[1])), text(0, number)).await;
            learner.insert(of(ada, Some(garage)), text(2, number)).await;
            learner.insert(of(ben, None), text(1, number)).await;
        }
        test.sql(&format!("UPDATE depaper_users SET is_active = false WHERE id = {closed}")).await;
        assert_eq!(learner.learn().await, Trained::Learned { models: 2, documents: 16, labels: 2 });
        assert_eq!(learner.learn().await, Trained::Unchanged);
        let working = learner.importer.start().await;
        let look = async |owner, topic, number, expected| {
            let document = learner.import(&working, &text(topic, number), Some(owner)).await;
            assert_eq!(document.correspondent_id, expected, "{owner} {topic}");
        };
        look(ada, 0, 30, Some(powers[0])).await;
        look(ben, 0, 31, Some(powers[1])).await;
        look(ada, 2, 32, Some(garage)).await;
        // Ben knows nothing like this letter.
        look(ben, 2, 33, None).await;
        look(closed, 0, 34, None).await;
        // Everybody can see this document, and each one gets the own suggestion.
        let shared = learner.insert(NewDocument::default(), text(0, 36)).await;
        for (user, expected) in [(ada, powers[0]), (ben, powers[1])] {
            let user = test.actor(user).await;
            let found = working.imports.suggestions(&user, shared).await.unwrap();
            assert_eq!(found.correspondents, [expected]);
        }
        // The server knows nothing yet about what a superuser sees, and what everybody does.
        let system = learner.import(&working, &text(0, 35), None).await;
        assert_eq!(labels(&system), NOTHING);

        // Now Ada sees the letters of Ben with his label. She files such a letter under her
        // own one, and both count as the same.
        test.sql(&format!(
            "INSERT INTO depaper_object_user_grants (object_kind, object_id, user_id, can_view, can_change, can_delete) \
             SELECT 'document', id, {ada}, true, false, false FROM depaper_documents WHERE owner_id = {ben}"
        )).await;
        test.sql(&format!(
            "INSERT INTO depaper_object_user_grants (object_kind, object_id, user_id, can_view, can_change, can_delete) \
             VALUES ('correspondent', {}, {ada}, true, false, false)", powers[1]
        )).await;
        assert!(matches!(learner.learn().await, Trained::Learned { .. }));
        look(ada, 0, 40, Some(powers[0])).await;
        look(ben, 0, 41, Some(powers[1])).await;
        // His label is hidden from her again, and his letters are not.
        test.sql("DELETE FROM depaper_object_user_grants WHERE object_kind = 'correspondent'").await;
        look(ada, 0, 42, None).await;
        working.stop().await;
    }

    async fn nobody_learns_from_what_is_hidden(database: TestDatabase) {
        let learner = Learner::new(database).await;
        let [ada, ben] = learner.users(["ada", "ben"]).await;
        let power = learner.sender("Power", ada).await;
        let garage = learner.sender("Garage", ada).await;
        let everybody = learner.test().create::<Correspondent>(automatic("Bank")).await.object.label.id;
        for number in 0..8 {
            learner.insert(of(ada, Some(power)), text(0, number)).await;
            learner.insert(of(ada, Some(garage)), text(2, number)).await;
            let document = NewDocument { correspondent: Some(everybody), ..Default::default() };
            learner.insert(document, text(3, number)).await;
        }
        learner.insert(of(ben, None), "minutes of a meeting".into()).await;
        assert_eq!(learner.learn().await, Trained::Learned { models: 3, documents: 24, labels: 3 });
        let before = learner.models();
        let ask = async |words: &str| {
            let working = learner.importer.start().await;
            let mut answers = Vec::new();
            for begin in ["electricity meter tariff", "engine brake", "electricity engine oil"] {
                let text = format!("{begin} {words}");
                answers.push(learner.import(&working, &text, Some(ada)).await.correspondent_id);
            }
            working.stop().await;
            answers
        };

        // Ben has private letters with words that nobody else has, and labels for them. One
        // has a name that Ada uses too, and one of her words is the word of a hidden label.
        let hidden = [learner.sender("Clinic", ben).await, learner.sender("power", ben).await];
        for number in 0..30 {
            let text = format!("oncology clinic electricity meter chemotherapy {}", text(0, number));
            learner.insert(of(ben, Some(hidden[number % 2])), text).await;
        }
        for file in learner.files() {
            fs::remove_file(file).unwrap();
        }
        assert_eq!(learner.learn().await, Trained::Learned { models: 3, documents: 39, labels: 3 });
        let after = learner.models();
        // The ones of Ada and of the documents without an owner are the same, bit for bit.
        assert_eq!(before.intersection(&after).count(), 2);
        // So words of Ben get the same answers as words that are nowhere.
        for (of_ben, nowhere) in [("oncology", "archeology"), ("clinic chemotherapy", "castle excavation")] {
            assert_eq!(ask(of_ben).await, ask(nowhere).await);
        }
        // And a label with the name of a hidden one changes nothing.
        let answers = ask("oncology clinic oncology clinic").await;
        learner.sender("Clinic", ada).await;
        assert_eq!(ask("oncology  clinic oncology clinic").await, answers);
    }

    async fn a_change_of_the_rights_ends_the_use_of_a_model(database: TestDatabase) {
        let learner = Learner::new(database).await;
        let test = learner.test();
        let [ada, ben] = learner.users(["ada", "ben"]).await;
        let power = learner.sender("Power", ada).await;
        let mut of_ben = Vec::new();
        for number in 0..8 {
            learner.insert(of(ada, Some(power)), text(0, number)).await;
            learner.insert(of(ada, None), text(1, number)).await;
            of_ben.push(learner.insert(of(ben, None), text(2, number)).await);
        }
        let share = async |id: i64| {
            test.sql(&format!(
                "INSERT INTO depaper_object_user_grants (object_kind, object_id, user_id, can_view, can_change, can_delete) \
                 VALUES ('document', {id}, {ada}, true, false, false)"
            )).await;
        };
        share(of_ben[0]).await;
        let working = learner.importer.start().await;
        let gets_a_label = async |number| {
            let document = learner.import(&working, &text(0, number), Some(ada)).await;
            document.correspondent_id == Some(power)
        };
        assert!(!gets_a_label(20).await);
        learner.learn().await;
        assert!(gets_a_label(21).await);
        // Ada does not see this document anymore, or she sees another one.
        test.sql("DELETE FROM depaper_object_user_grants").await;
        assert!(!gets_a_label(22).await);
        learner.learn().await;
        assert!(gets_a_label(23).await);
        share(of_ben[1]).await;
        assert!(!gets_a_label(24).await);
        learner.learn().await;
        assert!(gets_a_label(25).await);
        // A document in the trash is still in the model, until it is gone for good.
        let delete = async |id: i64| {
            test.sql(&format!("DELETE FROM depaper_documents WHERE id = {id}")).await;
        };
        let time = "(SELECT MAX(modified_at) + 1 FROM (SELECT modified_at FROM depaper_documents) AS all_of_them)";
        test.sql(&format!("UPDATE depaper_documents SET deleted_at = {time} WHERE id IN (1, 2)")).await;
        assert!(gets_a_label(26).await);
        delete(1).await;
        assert!(!gets_a_label(27).await);
        // The next training does not see the other one, so its end changes nothing.
        learner.learn().await;
        assert!(gets_a_label(28).await);
        delete(2).await;
        assert!(gets_a_label(29).await);
        // The label is hidden now.
        test.sql(&format!("UPDATE depaper_correspondents SET owner_id = {ben} WHERE id = {power}")).await;
        assert!(!gets_a_label(30).await);
        working.stop().await;
    }

    async fn a_missing_model_does_not_wait_for_the_schedule(database: TestDatabase) {
        let learner = Learner::new(database).await;
        let topics = learner.topics().await;
        learner.learn().await;
        let archive = learner.test().archive.clone();
        let learning = tokio::spawn(async move { archive.learn_when_needed().await });
        let is_planned = async || {
            let tasks = learner.importer.records().await;
            tasks.iter().any(|(_, task)| task.status == "pending")
        };
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(!is_planned().await);
        let working = learner.importer.start().await;
        let document = learner.import(&working, &text(0, 20), None).await;
        assert_eq!(document.correspondent_id, Some(topics[0][0]));
        // Ada does not see everything, so she needs another model, and there is none.
        let [ada, ben] = learner.users(["ada", "ben"]).await;
        learner.insert(of(ben, None), text(1, 21)).await;
        let document = learner.import(&working, &text(0, 22), Some(ada)).await;
        assert_eq!(labels(&document), NOTHING);
        working.stop().await;
        let planned = async {
            while !is_planned().await {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(30), planned).await.unwrap();
        learning.abort();
    }

    async fn a_user_without_an_own_model_gets_the_common_one(database: TestDatabase) {
        let mut learner = Learner::new(database).await;
        let topics = learner.topics().await;
        let [ada, ben] = learner.users(["ada", "ben"]).await;
        let secret = learner.sender("Secret", ben).await;
        learner.insert(of(ben, Some(secret)), "oncology clinic".into()).await;
        // Some documents that everybody can see have a sender that Ada cannot see. She has one
        // of the same name, and that must not become known by the answer.
        let hidden = topics[1][0];
        learner.test().sql(&format!(
            "UPDATE depaper_correspondents SET owner_id = {ben} WHERE id = {hidden}"
        )).await;
        learner.sender("Dentist", ada).await;
        assert!(matches!(learner.learn().await, Trained::Learned { models: 2, .. }));
        let working = learner.importer.start().await;
        let document = learner.import(&working, &text(0, 20), Some(ada)).await;
        let [correspondent, kind, path, tag] = topics[0];
        assert_eq!(labels(&document), ([Some(correspondent), Some(kind), Some(path)], &[tag][..]));
        let document = learner.import(&working, &text(1, 20), Some(ada)).await;
        let [_, kind, path, tag] = topics[1];
        assert_eq!(labels(&document), ([None, Some(kind), Some(path)], &[tag][..]));
        let document = learner.import(&working, "oncology clinic!", Some(ada)).await;
        assert_eq!(labels(&document), NOTHING);
        // A new document without an owner has the hidden one.
        let document = learner.import(&working, &text(1, 21), None).await;
        assert_eq!(document.correspondent_id, Some(hidden));
        working.stop().await;

        // The hidden one is the best for this text. It is never given to Ada, and takes its
        // share, so the next one is too uncertain. Without a limit, she gets it.
        learner.set(0.0, 256 << 20);
        let working = learner.importer.start().await;
        let both = "tooth filling treatment patient gum dental electricity meter kilowatt hours";
        let document = learner.import(&working, &format!("{both}!"), None).await;
        assert_eq!(document.correspondent_id, Some(hidden));
        let document = learner.import(&working, &format!("{both}?"), Some(ada)).await;
        assert_eq!(document.correspondent_id, Some(topics[0][0]));
        working.stop().await;
        learner.set(0.3, 256 << 20);
        let working = learner.importer.start().await;
        let document = learner.import(&working, &format!("{both} "), Some(ada)).await;
        assert_eq!(document.correspondent_id, None);
        working.stop().await;
    }

    async fn a_name_counts_only_for_somebody_who_may_see_it(database: TestDatabase) {
        let learner = Learner::new(database).await;
        let test = learner.test();
        let (ada, _) = test.user("ada", &["add_document", "view_document", "add_tag"]).await;
        let (ben, _) = test.user("ben", &["add_document", "view_document", "view_tag"]).await;
        let common = test.create::<Tag>(automatic_tag("Divorce")).await.object.label.id;
        let mut own = Vec::new();
        for owner in [ada, ben] {
            let sharing = owned_by(Some(owner));
            let tag = test.archive.create::<Tag>(&test.system, automatic_tag("divorce"), sharing);
            own.push(tag.await.unwrap().shown().unwrap().object.label.id);
        }
        for number in 0..12 {
            let document = NewDocument { tags: vec![common], ..Default::default() };
            learner.insert(document, text(1, number)).await;
            learner.insert(of(ada, None), text(0, number)).await;
            learner.insert(of(ben, None), text(0, number)).await;
        }
        assert_eq!(learner.learn().await, Trained::Learned { models: 3, documents: 24, labels: 2 });
        let working = learner.importer.start().await;
        for has_own_model in [true, false] {
            if !has_own_model {
                // They see another set of documents now, so the common one answers.
                test.sql(&format!(
                    "DELETE FROM depaper_documents WHERE owner_id IN ({ada}, {ben}) AND id < 10"
                )).await;
            }
            // Ada knows only that there is a tag with this number, and Ben can read its name.
            for (user, expected) in [(ada, common), (ben, own[1])] {
                let text = format!("{} for {user}, {has_own_model}", text(1, 3));
                let document = learner.import(&working, &text, Some(user)).await;
                assert_eq!(document.tags, [expected], "{user} {has_own_model}");
            }
        }
        working.stop().await;
    }

    async fn an_inbox_tag_that_nobody_can_see_does_not_count(database: TestDatabase) {
        let learner = Learner::new(database).await;
        let test = learner.test();
        let [ada, ben] = learner.users(["ada", "ben"]).await;
        let power = learner.sender("Power", ada).await;
        let mut documents = Vec::new();
        for number in 0..4 {
            documents.push(learner.insert(of(ada, Some(power)), text(0, number)).await);
        }
        let inbox = TagInput { is_inbox_tag: Some(true), label: named("Inbox"), ..Default::default() };
        let inbox = test.archive.create::<Tag>(&test.system, inbox, owned_by(Some(ben))).await;
        let inbox = inbox.unwrap().shown().unwrap().object.label.id;
        test.sql(&format!(
            "INSERT INTO depaper_document_tags (document_id, tag_id) VALUES ({}, {inbox})", documents[0]
        )).await;
        assert_eq!(learner.learn().await, Trained::Learned { models: 1, documents: 4, labels: 1 });
        // Now Ada sees it, and the document waits for her.
        test.sql(&format!("UPDATE depaper_tags SET owner_id = {ada} WHERE id = {inbox}")).await;
        learner.insert(of(ben, None), text(1, 1)).await;
        assert_eq!(learner.learn().await, Trained::Learned { models: 1, documents: 3, labels: 1 });
    }
}

/// More users than one training looks at.
const MANY: usize = 24;

impl Learner {
    /// Their new documents get an inbox tag, so nobody learns from them.
    async fn many_users(&self) -> [i64; MANY] {
        let inbox = TagInput {
            is_inbox_tag: Some(true),
            label: named("Inbox"),
            ..Default::default()
        };
        self.test().create::<Tag>(inbox).await;
        let names: [String; MANY] = std::array::from_fn(|number| format!("user{number}"));
        self.users(names.each_ref().map(|name| &**name)).await
    }
}

#[tokio::test]
async fn each_user_has_a_turn() {
    let database = TestDatabase::create(depaper_database::System::Sqlite).await;
    let learner = Learner::new(database).await;
    let users = learner.many_users().await;
    let mut senders = Vec::new();
    for user in users {
        let sender = learner.sender("Power", user).await;
        for number in 0..3 {
            let power = format!("{} for {user}", text(0, number));
            learner.insert(of(user, Some(sender)), power).await;
            let other = format!("{} for {user}", text(1, number));
            learner.insert(of(user, None), other).await;
        }
        senders.push(sender);
    }
    // All of them need their model before each training, always in the same order.
    let working = learner.importer.start().await;
    let mut without = Vec::new();
    for round in 0..3 {
        without.clear();
        for (user, sender) in users.into_iter().zip(&senders) {
            let text = format!("{} for {user} in {round}", text(0, 5));
            let document = learner.import(&working, &text, Some(user)).await;
            if document.correspondent_id != Some(*sender) {
                without.push(user);
            }
        }
        learner.learn().await;
    }
    working.stop().await;
    assert_eq!(without, [0; 0]);
}

#[tokio::test]
async fn users_without_work_keep_nobody_out() {
    let database = TestDatabase::create(depaper_database::System::Sqlite).await;
    let learner = Learner::new(database).await;
    let test = learner.test();
    let users = learner.many_users().await;
    // Nobody but the last one has checked a document.
    let last = users[MANY - 1];
    let sender = learner.sender("Power", last).await;
    learner.insert(of(last, Some(sender)), text(0, 1)).await;
    let working = learner.importer.start().await;
    for user in users {
        learner
            .import(&working, &format!("letter for {user}"), Some(user))
            .await;
    }
    working.stop().await;
    let plan = || test.archive.plan_training(Trigger::Scheduled);
    assert!(!plan().await.unwrap());
    assert!(plan().await.unwrap());
}

/// Each user can have own rules, and one of these requests must not keep the others waiting.
#[tokio::test]
async fn suggestions_do_not_wait_for_slow_rules() {
    let database = TestDatabase::create(depaper_database::System::Sqlite).await;
    let learner = Learner::new(database).await;
    let topics = learner.topics().await;
    learner.learn().await;
    let test = learner.test();
    for number in 0..150 {
        let rule = LabelInput {
            match_text: Some(r"((a+)+)\2$".into()),
            match_algorithm: Some(MatchAlgorithm::RegularExpression),
            ..named(&format!("Slow {number}"))
        };
        let tag = TagInput {
            label: rule,
            ..Default::default()
        };
        test.create::<Tag>(tag).await;
    }
    let text = format!("{} on 13.02.2024. {}!", text(0, 7), "a".repeat(60));
    let document = learner.insert(NewDocument::default(), text).await;
    let working = learner.importer.start().await;
    let start = Instant::now();
    let system = Actor::system();
    let found = working.imports.suggestions(&system, document).await;
    let found = found.unwrap();
    let time = start.elapsed();
    working.stop().await;
    assert!(time < Duration::from_secs(15), "{time:?}");
    assert_eq!(found.correspondents, [topics[0][0]]);
    assert_eq!(found.tags, [topics[0][3]]);
    assert_eq!(found.dates.len(), 1);
}

#[tokio::test]
async fn a_training_that_fails_or_stops_keeps_the_old_model() {
    let database = TestDatabase::create(depaper_database::System::Sqlite).await;
    let learner = Learner::new(database).await;
    #[cfg(target_os = "linux")]
    let mut learner = learner;
    learner.topics().await;
    learner.learn().await;
    let before = learner.state();
    learner.insert(NewDocument::default(), text(0, 60)).await;
    // This is not enough for anything.
    #[cfg(target_os = "linux")]
    {
        learner.set(0.3, 1 << 20);
        let error = learner
            .test()
            .archive
            .learn_labels(|_| ())
            .await
            .unwrap_err();
        let error = depaper_core::reasons(&error);
        assert!(error.contains("memory"), "{error}");
        assert_eq!(learner.state(), before);
        learner.set(0.3, 256 << 20);
    }
    // Without a place for the result, it does not begin.
    let (folder, away) = (learner.folder(), learner.importer.path("away"));
    fs::rename(&folder, &away).unwrap();
    fs::write(&folder, "a file").unwrap();
    let archive = &learner.test().archive;
    let error = archive.learn_labels(|step| panic!("{step:?}")).await;
    assert!(matches!(error, Err(Error::ModelFile { .. })), "{error:?}");
    fs::remove_file(&folder).unwrap();
    fs::rename(&away, &folder).unwrap();
    // The database fails after the process has begun.
    let rename = async |from: &str, to: &str| {
        let texts = format!("ALTER TABLE {from} RENAME TO {to}");
        learner.test().sql(&texts).await;
    };
    rename("depaper_document_texts", "gone").await;
    let archive = &learner.test().archive;
    let failed = tokio::time::timeout(Duration::from_secs(30), archive.learn_labels(|_| ()));
    let error = failed.await.expect("nobody waits for more documents");
    assert!(matches!(error, Err(Error::Database(_))), "{error:?}");
    assert_eq!(learner.state(), before);
    rename("gone", "depaper_document_texts").await;
    // Whoever waits for the training goes away at the first sign of it.
    let sign = tokio::sync::Notify::new();
    tokio::select! {
        trained = learner.test().archive.learn_labels(|_| sign.notify_one()) => panic!("{trained:?}"),
        () = sign.notified() => {}
    }
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(learner.state(), before);
    let own = std::process::id();
    let children = fs::read_to_string(format!("/proc/{own}/task/{own}/children"));
    assert_eq!(children.unwrap_or_default().trim(), "");
    assert!(matches!(
        learner.learn().await,
        Trained::Learned {
            models: 1,
            documents: 33,
            ..
        }
    ));
}
