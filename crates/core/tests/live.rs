//! Who hears what through a live connection, and until when.

mod common;

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use common::documents::insert;
use common::live::{browser, mark, next, reader, session, superuser, tell, write};
use common::{NewDocument, Test, TestDatabase, holders, owned_by, random_password};
use depaper_core::{
    Archive, Audience, BulkEnd, BulkOperation, Document, DocumentInput, GrantsInput, HoldersInput,
    ImportProgress, ImportStep, ListenerEnd, LiveMessage, NewPassword, SharingInput, Tag, TagInput,
    User, UserInput,
};
use depaper_database::System;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use serde_json::json;

const SEE: &[&str] = &["view_document"];

async fn private_document(test: &Test, owner: i64) -> i64 {
    let document = NewDocument {
        owner: Some(owner),
        ..Default::default()
    };
    document.insert(&test.database).await
}

async fn change(test: &Test, id: i64, sharing: SharingInput) {
    let document = test.archive.open::<Document>(&test.system, id).await;
    let input = DocumentInput {
        title: Some("Other title".into()),
        ..Default::default()
    };
    let document = document.unwrap();
    let changed = document.change(&input, &sharing, Default::default());
    changed.await.unwrap();
}

/// Lets only these users and groups see the document, besides the owner.
fn shared(users: &[i64], groups: &[i64]) -> SharingInput {
    let view = common::all_of(&holders(users, groups));
    SharingInput {
        owner: None,
        grants: Some(GrantsInput {
            view,
            change: HoldersInput::default(),
        }),
    }
}

/// The documents in the messages about changes, and who can see them.
fn changes(heard: Vec<LiveMessage>) -> Vec<(i64, Audience)> {
    let of = |message| match message {
        LiveMessage::DocumentChanged {
            id,
            modified_at,
            audience,
        } => {
            assert!(modified_at > 1_700_000_000_000_000, "it is the old time");
            (id, audience)
        }
        other => panic!("{other:?}"),
    };
    heard.into_iter().map(of).collect()
}

fn audience(owner: Option<i64>, users: &[i64], groups: &[i64]) -> Audience {
    Audience {
        owner,
        users: users.into(),
        groups: groups.into(),
    }
}

fn progress(step: &str, document: Option<i64>, audience: &Audience) -> serde_json::Value {
    json!({
        "kind": "import",
        "task_id": "7f3a",
        "file_name": "letter.pdf",
        "step": step,
        "document_id": document,
        "audience": audience,
    })
}

on_every_system! {
    async fn a_change_reaches_everybody_who_can_see_the_document(test: TestDatabase) {
        let test = Test::new(test).await;
        let mut anna = reader(&test, "anna", SEE).await;
        let mut ben = reader(&test, "ben", SEE).await;
        let mut carl = reader(&test, "carl", &[]).await;
        let mut root = superuser(&test).await;
        let id = private_document(&test, anna.user).await;

        change(&test, id, SharingInput::default()).await;
        let private = vec![(id, audience(Some(anna.user), &[], &[]))];
        assert_eq!(changes(anna.heard(&test).await), private);
        assert_eq!(changes(root.heard(&test).await), private);
        assert_eq!(ben.heard(&test).await, []);
        assert_eq!(carl.heard(&test).await, []);

        // The change that shares the document is the first one that Ben hears.
        // Carl lacks the global permission.
        change(&test, id, shared(&[ben.user, carl.user], &[])).await;
        let users = [ben.user, carl.user];
        let known = vec![(id, audience(Some(anna.user), &users, &[]))];
        assert_eq!(changes(anna.heard(&test).await), known);
        assert_eq!(changes(ben.heard(&test).await), known);
        assert_eq!(carl.heard(&test).await, []);

        change(&test, id, shared(&[], &[])).await;
        assert_eq!(changes(anna.heard(&test).await), private);
        assert_eq!(ben.heard(&test).await, []);

        // Without an owner, the document is for everybody with the permission.
        change(&test, id, owned_by(None)).await;
        let public = vec![(id, audience(None, &[], &[]))];
        for browser in [&mut anna, &mut ben] {
            assert_eq!(changes(browser.heard(&test).await), public);
        }
        assert_eq!(carl.heard(&test).await, []);
    }

    async fn a_change_of_the_rights_applies_to_an_open_connection(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", SEE).await;
        let mut ben = reader(&test, "ben", &[]).await;
        let id = private_document(&test, anna).await;
        let group = test.group("accounting", SEE).await;
        change(&test, id, shared(&[], &[group])).await;
        assert_eq!(ben.heard(&test).await, []);

        test.join(ben.user, &[group]).await;
        change(&test, id, SharingInput::default()).await;
        let known = audience(Some(anna), &[], &[group]);
        assert_eq!(changes(ben.heard(&test).await), [(id, known)]);

        // The event is written before Ben loses the right, and he hears nothing.
        let mut transaction = test.database.begin().await.unwrap();
        write(&mut transaction, json!({"kind": "document_changed", "id": id})).await;
        let leave = Query::delete()
            .from_table(Alias::new("depaper_user_groups"))
            .and_where(Expr::col(Alias::new("user_id")).eq(ben.user))
            .take();
        transaction.execute(&leave).await.unwrap();
        transaction.commit().await.unwrap();
        assert_eq!(ben.heard(&test).await, []);
    }

    async fn only_whoever_could_see_a_document_hears_that_it_is_deleted(test: TestDatabase) {
        let test = Test::new(test).await;
        let mut anna = reader(&test, "anna", SEE).await;
        let mut ben = reader(&test, "ben", SEE).await;
        let mut carl = reader(&test, "carl", &[]).await;
        let private = private_document(&test, anna.user).await;
        let public = NewDocument::default().insert(&test.database).await;
        for id in [private, public] {
            test.archive.move_to_trash(&test.system, id).await.unwrap();
        }
        let deleted = |id| LiveMessage::DocumentsDeleted(vec![id]);
        assert_eq!(anna.heard(&test).await, [deleted(private), deleted(public)]);
        assert_eq!(ben.heard(&test).await, [deleted(public)]);
        assert_eq!(carl.heard(&test).await, []);

        // One message about both has only the part for the reader.
        tell(&test, json!({"kind": "documents_deleted", "ids": [private, public]})).await;
        let both = LiveMessage::DocumentsDeleted(vec![private, public]);
        assert_eq!(anna.heard(&test).await, [both]);
        assert_eq!(ben.heard(&test).await, [deleted(public)]);
    }

    async fn the_progress_of_an_import_is_for_whoever_will_see_the_document(test: TestDatabase) {
        let test = Test::new(test).await;
        let group = test.group("accounting", SEE).await;
        // Whoever uploads a file may follow it, also without this permission.
        let mut owner = reader(&test, "owner", &["add_document"]).await;
        let mut root = superuser(&test).await;
        let mut other = reader(&test, "other", SEE).await;
        let mut friend = reader(&test, "friend", SEE).await;
        let mut member = reader(&test, "member", &[]).await;
        let mut nobody = reader(&test, "nobody", &[]).await;
        test.join(member.user, &[group]).await;

        let shared = audience(Some(owner.user), &[friend.user, nobody.user], &[group]);
        tell(&test, progress("parsing_document", None, &shared)).await;
        let expected = |audience: &Audience| {
            [LiveMessage::Import(ImportProgress {
                task_id: "7f3a".into(),
                file_name: "letter.pdf".into(),
                step: ImportStep::ParsingDocument,
                document_id: None,
                audience: audience.clone(),
                sender: None,
            })]
        };
        for browser in [&mut owner, &mut root, &mut friend, &mut member] {
            assert_eq!(browser.heard(&test).await, expected(&shared));
        }
        for browser in [&mut other, &mut nobody] {
            assert_eq!(browser.heard(&test).await, []);
        }

        let public = audience(None, &[], &[]);
        tell(&test, progress("parsing_document", None, &public)).await;
        for browser in [&mut root, &mut friend, &mut other, &mut member] {
            assert_eq!(browser.heard(&test).await, expected(&public));
        }
        for browser in [&mut owner, &mut nobody] {
            assert_eq!(browser.heard(&test).await, []);
        }
    }

    async fn trash_details_of_an_import_stay_with_the_sender(test: TestDatabase) {
        let test = Test::new(test).await;
        let mut anna = reader(&test, "anna", SEE).await;
        let mut ben = reader(&test, "ben", SEE).await;
        let mut carl = reader(&test, "carl", SEE).await;
        let mut root = superuser(&test).await;
        let invited = audience(Some(ben.user), &[carl.user], &[]);
        let unowned = audience(None, &[], &[]);
        for (detail, expected, simple) in [
            ("document_already_exists_in_trash", ImportStep::DocumentAlreadyExistsInTrash, ImportStep::DocumentAlreadyExists),
            ("asn_already_exists_in_trash", ImportStep::AsnAlreadyExistsInTrash, ImportStep::AsnAlreadyExists),
        ] {
            let mut event = progress(detail, None, &invited);
            event["sender"] = json!(anna.user);
            tell(&test, event).await;
            for (browser, step) in [(&mut anna, expected), (&mut root, expected), (&mut ben, simple), (&mut carl, simple)] {
                let heard = browser.heard(&test).await;
                let [LiveMessage::Import(import)] = heard.as_slice() else { panic!("{heard:?}") };
                assert_eq!(import.step, step);
            }
            // A folder without an owner already checked the rights of an ordinary reader.
            tell(&test, progress(detail, None, &unowned)).await;
            for browser in [&mut anna, &mut root, &mut ben, &mut carl] {
                let heard = browser.heard(&test).await;
                let [LiveMessage::Import(import)] = heard.as_slice() else { panic!("{heard:?}") };
                assert_eq!(import.step, expected);
            }
        }
    }

    async fn the_end_of_an_import_follows_the_rights_of_the_document(test: TestDatabase) {
        let test = Test::new(test).await;
        let mut anna = reader(&test, "anna", SEE).await;
        let mut ben = reader(&test, "ben", SEE).await;
        let id = private_document(&test, ben.user).await;
        let end = |id, audience: &Audience| {
            [LiveMessage::Import(ImportProgress {
                task_id: "7f3a".into(),
                file_name: "letter.pdf".into(),
                step: ImportStep::Finished,
                document_id: id,
                audience: audience.clone(),
                sender: None,
            })]
        };
        // Anna has sent the file, and somebody has given the document to Ben.
        let at_the_import = audience(Some(anna.user), &[anna.user], &[]);
        tell(&test, progress("finished", Some(id), &at_the_import)).await;
        let of_ben = audience(Some(ben.user), &[], &[]);
        assert_eq!(ben.heard(&test).await, end(Some(id), &of_ben));
        let of_anna = audience(Some(anna.user), &[], &[]);
        assert_eq!(anna.heard(&test).await, end(None, &of_anna));

        // A workflow can decide it before the document is there. Anna still hears each step,
        // and not who gets the document.
        for (step, document) in [("parsing_document", None), ("finished", Some(id))] {
            let mut message = progress(step, document, &of_ben);
            message["sender"] = json!(anna.user);
            tell(&test, message).await;
            let [LiveMessage::Import(heard)] = &anna.heard(&test).await[..] else {
                panic!("not one message");
            };
            assert_eq!((heard.document_id, &heard.audience), (None, &of_anna), "{step}");
            assert_eq!(ben.heard(&test).await.len(), 1);
        }

        // A document that is not there is no secret for its sender either.
        tell(&test, progress("finished", Some(987_654), &at_the_import)).await;
        assert_eq!(ben.heard(&test).await, []);
        assert_eq!(anna.heard(&test).await, end(None, &of_anna));
    }

    async fn the_upload_panel_follows_the_sender_after_a_transfer(test: TestDatabase) {
        let test = Test::new(test).await;
        let mut anna = reader(&test, "anna", SEE).await;
        let mut ben = reader(&test, "ben", SEE).await;
        let id = private_document(&test, ben.user).await;
        change(&test, id, shared(&[anna.user], &[])).await;
        for page in [&mut anna, &mut ben] {
            page.listener = test.archive.listen_with_imports(&page.session).await.unwrap().unwrap();
            page.heard(&test).await;
        }
        let mut ordinary = browser(&test, anna.user).await;
        let original = audience(Some(anna.user), &[], &[]);
        tell(&test, progress("finished", Some(id), &original)).await;
        let LiveMessage::OwnImport(own) = next(&mut anna.listener).await.unwrap() else {
            panic!("the upload no longer belongs to the sender");
        };
        assert!(matches!(next(&mut anna.listener).await, Ok(LiveMessage::ImportTasks(_))));
        assert_eq!(own.audience.owner, Some(ben.user));
        assert_eq!(ben.heard(&test).await, [LiveMessage::Import(own.clone())]);
        assert_eq!(ordinary.heard(&test).await, [LiveMessage::Import(own)]);
    }

    async fn the_state_of_a_bulk_operation_is_only_for_its_user(test: TestDatabase) {
        let test = Test::new(test).await;
        let mut anna = reader(&test, "anna", SEE).await;
        let mut ben = reader(&test, "ben", SEE).await;
        let mut root = superuser(&test).await;
        let end = json!({"failure": "Two documents are gone."});
        let operation = json!({"task_id": "9b", "method": "delete", "end": end});
        tell(&test, json!({"kind": "bulk_operation", "user": anna.user, "operation": operation}))
            .await;
        let expected = BulkOperation {
            task_id: "9b".into(),
            method: "delete".into(),
            end: BulkEnd::Failure("Two documents are gone.".into()),
            page_failures: None,
        };
        assert_eq!(anna.heard(&test).await, [LiveMessage::BulkOperation(expected)]);
        assert_eq!(ben.heard(&test).await, []);
        assert_eq!(root.heard(&test).await, []);
    }

    async fn a_connection_ends_with_its_session(test: TestDatabase) {
        let test = Test::new(test).await;
        let mut anna = reader(&test, "anna", SEE).await;
        let mut other_device = browser(&test, anna.user).await;
        test.archive.end_session(&anna.session).await.unwrap();
        change(&test, private_document(&test, anna.user).await, owned_by(None)).await;
        assert_eq!(anna.end().await, ListenerEnd::SessionOver);
        assert_eq!(changes(other_device.heard(&test).await).len(), 1);
        assert!(test.archive.listen(&anna.session).await.unwrap().is_none());
        assert!(test.archive.listen("something").await.unwrap().is_none());

        // A new password ends all sessions, and so does the end of the account.
        let password = UserInput {
            password: Some(NewPassword::new(random_password())),
            ..Default::default()
        };
        test.change::<User>(anna.user, password).await;
        assert_eq!(other_device.end().await, ListenerEnd::SessionOver);
        let mut again = browser(&test, anna.user).await;
        let inactive = UserInput {
            is_active: Some(false),
            ..Default::default()
        };
        test.change::<User>(anna.user, inactive).await;
        assert_eq!(again.end().await, ListenerEnd::SessionOver);

        let (ben, _) = test.user("ben", SEE).await;
        let session = session(&test, ben, Duration::from_secs(2)).await;
        let mut short = test.archive.listen(&session).await.unwrap().unwrap();
        assert_eq!(next(&mut short).await, Err(ListenerEnd::SessionOver));
    }

    async fn a_connection_hears_other_servers_but_nothing_from_before(test: TestDatabase) {
        let mut test = Test::new(test).await;
        let (anna, _) = test.user("anna", SEE).await;
        let id = private_document(&test, anna).await;
        change(&test, id, SharingInput::default()).await;
        let mut anna = browser(&test, anna).await;
        test.archive = Archive::new(test.database.clone());
        assert_eq!(anna.heard(&test).await, []);
        change(&test, id, SharingInput::default()).await;
        assert_eq!(changes(anna.heard(&test).await).len(), 1);
    }

    async fn an_event_is_not_lost_when_a_later_one_is_faster(test: TestDatabase) {
        // SQLite has one writer at a time.
        if test.settings.system() == System::Sqlite {
            return;
        }
        let test = Test::new(test).await;
        let mut anna = reader(&test, "anna", SEE).await;
        let slow = private_document(&test, anna.user).await;
        let fast = private_document(&test, anna.user).await;
        change(&test, slow, SharingInput::default()).await;
        change(&test, fast, SharingInput::default()).await;
        assert_eq!(anna.heard(&test).await.len(), 2);

        let mut transaction = test.database.begin().await.unwrap();
        write(&mut transaction, json!({"kind": "documents_changed", "ids": [slow]})).await;
        tell(&test, json!({"kind": "documents_changed", "ids": [fast]})).await;
        assert_eq!(changes(anna.heard(&test).await)[0].0, fast);
        transaction.commit().await.unwrap();
        assert_eq!(changes(anna.heard(&test).await)[0].0, slow);
        assert_eq!(anna.heard(&test).await, []);
    }

    async fn a_tag_with_a_new_parent_changes_many_documents(test: TestDatabase) {
        let test = Test::new(test).await;
        let parent = test.tag("Parent", None).await;
        let child = test.tag("Child", None).await;
        let mut anna = reader(&test, "anna", SEE).await;
        let mut ben = reader(&test, "ben", SEE).await;
        let mut document = NewDocument { tags: vec![child], ..Default::default() };
        let mut open = Vec::new();
        for _ in 0..1000 {
            open.push(document.insert(&test.database).await);
        }
        document.owner = Some(ben.user);
        let private = document.insert(&test.database).await;
        let below = TagInput { parent_id: Some(Some(parent)), ..Default::default() };
        test.change::<Tag>(child, below).await;
        let ids = |heard| changes(heard).into_iter().map(|(id, _)| id).collect::<Vec<_>>();
        let mut of_ben = ids(ben.heard(&test).await);
        // The connection of Anna has all of her messages by now. It stays open.
        let mut of_anna = ids(anna.heard(&test).await);
        assert_eq!(anna.heard(&test).await, []);
        of_anna.sort_unstable();
        assert_eq!(of_anna, open);
        open.push(private);
        of_ben.sort_unstable();
        assert_eq!(of_ben, open);
    }

    async fn a_document_that_changes_twice_has_one_message(test: TestDatabase) {
        let test = Test::new(test).await;
        let mut anna = reader(&test, "anna", SEE).await;
        let id = private_document(&test, anna.user).await;
        let mut transaction = test.database.begin().await.unwrap();
        for ids in [vec![id], vec![id, id]] {
            write(&mut transaction, json!({"kind": "documents_changed", "ids": ids})).await;
        }
        transaction.commit().await.unwrap();
        assert_eq!(anna.heard(&test).await.len(), 1);
    }

    async fn a_client_that_does_not_read_has_to_connect_again(test: TestDatabase) {
        let test = Test::new(test).await;
        let mut anna = reader(&test, "anna", SEE).await;
        let mut ben = reader(&test, "ben", SEE).await;
        tell(&test, mark(anna.user)).await;
        repeat_all_events(&test, 14).await;
        // This one comes after all of the others.
        assert_eq!(ben.heard(&test).await, []);
        assert_eq!(anna.end().await, ListenerEnd::TooSlow);
        let mut again = browser(&test, anna.user).await;
        assert_eq!(again.heard(&test).await, []);
    }

    async fn a_long_table_has_nothing_for_a_new_connection(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", SEE).await;
        let id = private_document(&test, anna).await;
        tell(&test, json!({"kind": "documents_changed", "ids": [id]})).await;
        repeat_all_events(&test, 11).await;
        let mut anna = browser(&test, anna).await;
        assert_eq!(anna.heard(&test).await, []);
    }

    async fn an_event_that_nobody_understands_stops_nothing(test: TestDatabase) {
        let test = Test::new(test).await;
        let mut anna = reader(&test, "anna", SEE).await;
        tell(&test, json!({"kind": "from_the_future", "id": 1})).await;
        tell(&test, json!("text")).await;
        assert_eq!(anna.heard(&test).await, []);
    }

    async fn old_events_do_not_stay(test: TestDatabase) {
        const MINUTE: i64 = 60 * 1_000_000;
        let test = Test::new(test).await;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let now = i64::try_from(now.as_micros()).unwrap();
        // One is a little older than five minutes, and the other a little younger.
        for created_at in [now - 5 * MINUTE - 1, now - 4 * MINUTE] {
            let mut connection = test.database.connection().await.unwrap();
            let values = [("created_at", created_at.into()), ("event", "{}".into())];
            insert(&mut connection, "depaper_live_events", values).await;
        }
        let archive = test.archive.clone();
        let cleaner = tokio::spawn(async move { archive.forget_live_events().await });
        wait_for_events(&test, &[now - 4 * MINUTE]).await;
        // No other event follows, and this one goes too when it is old.
        test.sql(&format!("UPDATE depaper_live_events SET created_at = created_at - {MINUTE}")).await;
        tokio::time::pause();
        tokio::time::advance(Duration::from_secs(61)).await;
        tokio::time::resume();
        wait_for_events(&test, &[]).await;
        cleaner.abort();
    }

    async fn nobody_hears_what_happens_after_the_end_of_the_session(test: TestDatabase) {
        // Only this system can stop the server in the middle of a look.
        if test.settings.system() != System::Postgres {
            return;
        }
        let test = Test::new(test).await;
        let mut anna = reader(&test, "anna", SEE).await;
        // The server wants to read the events and has to wait. Whatever it has read
        // before that is old when the session ends and the event comes.
        test.sql(&format!(
            "BEGIN; LOCK TABLE depaper_live_events IN ACCESS EXCLUSIVE MODE; SELECT pg_sleep(2); \
             DELETE FROM depaper_sessions; \
             INSERT INTO depaper_live_events (created_at, event) VALUES (1, '{}'); COMMIT",
            mark(anna.user),
        )).await;
        assert_eq!(next(&mut anna.listener).await, Err(ListenerEnd::SessionOver));
    }
}

/// Doubles the rows of the table so many times.
async fn repeat_all_events(test: &Test, times: usize) {
    let double = "INSERT INTO depaper_live_events (created_at, event) \
                  SELECT created_at, event FROM depaper_live_events";
    for _ in 0..times {
        test.sql(double).await;
    }
}

/// Waits until the table has only the events from these times.
async fn wait_for_events(test: &Test, expected: &[i64]) {
    let read = Query::select()
        .column(Alias::new("created_at"))
        .from(Alias::new("depaper_live_events"))
        .take();
    let start = Instant::now();
    loop {
        let mut connection = test.database.connection().await.unwrap();
        let times: Vec<(i64,)> = connection.fetch_all(&read).await.unwrap();
        let times: Vec<_> = times.into_iter().map(|(time,)| time).collect();
        if times == expected {
            return;
        }
        let time = start.elapsed();
        assert!(time < Duration::from_secs(20), "{times:?} are still there");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn the_end_of_the_server_ends_all_connections() {
    let test = Test::new(TestDatabase::create(System::Sqlite).await).await;
    let mut anna = reader(&test, "anna", SEE).await;
    test.archive.stop_listening().await;
    assert_eq!(anna.end().await, ListenerEnd::ServerStops);
    assert!(test.archive.listen(&anna.session).await.unwrap().is_none());
}
