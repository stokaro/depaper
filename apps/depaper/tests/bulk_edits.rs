//! One change of many documents, from the request to the end of its task.

#[path = "../../../crates/core/tests/common/mod.rs"]
mod common;
mod importer;
mod killed;

use std::path::Path;
use std::time::{Duration, Instant};

use common::live::{browser, reader};
use common::{NewDocument, NewFile, Test, TestDatabase, holders};
use depaper_core::{
    Actor, Archive, BulkAction, BulkEdit, BulkEnd, BulkInput, BulkOperation, Document,
    DocumentSelection, Error, GrantsInput, HoldersInput, LiveMessage, Problems, Related,
    SharingDetails, SharingInput, SharingWay, Trash, Trigger,
};
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_database::{Database, System};
use depaper_storage::MediaStore;
use depaper_tasks::{Jobs, Limits, Patience};
use importer::{Importer, Record, Working, open, programs, settings};
use killed::{Server, read_database, server_settings, write_database};
use serde_json::{Value, json};

const EDITOR: [&str; 4] = [
    "view_document",
    "change_document",
    "view_tag",
    "view_customfield",
];

/// The changed documents of the server that dies.
const MANY: usize = 300;

fn edit(method: &'static str, input: BulkInput) -> BulkEdit {
    BulkEdit {
        method,
        action: BulkAction::Change(Box::new(input)),
        trigger: Trigger::ApiUpload,
    }
}

fn add_tag(tag: i64) -> BulkEdit {
    edit(
        "add_tag",
        BulkInput {
            add_tags: vec![tag],
            ..Default::default()
        },
    )
}

async fn start(test: &Test, user: i64, ids: &[i64], edit: &BulkEdit) -> Result<String, Error> {
    let actor = test.actor(user).await;
    let selection = DocumentSelection::Ids(ids.into());
    test.archive.start_bulk_edit(&actor, &selection, edit).await
}

async fn owned(test: &Test, owner: i64) -> i64 {
    NewDocument {
        owner: Some(owner),
        ..Default::default()
    }
    .insert(&test.database)
    .await
}

async fn share(test: &Test, document: i64, user: i64, can_change: bool) {
    test.sql(&format!(
        "INSERT INTO depaper_object_user_grants (object_kind, object_id, user_id, can_view, \
         can_change, can_delete) VALUES ('document', {document}, {user}, true, {can_change}, false)"
    ))
    .await;
}

async fn tags(test: &Test, id: i64) -> Vec<i64> {
    let found = test.archive.get::<Document>(&test.system, id, false).await;
    found.unwrap().object.tags
}

/// The end of an operation as its user hears it.
fn end(task_id: &str, method: &str, end: BulkEnd) -> LiveMessage {
    LiveMessage::BulkOperation(BulkOperation {
        task_id: task_id.into(),
        method: method.into(),
        end,
        page_failures: None,
    })
}

fn is_failure(record: &Record, error_type: &str, message: &str) {
    assert_eq!(record.status, "failure");
    assert_eq!(
        record.result,
        json!({ "error_type": error_type, "error_message": message })
    );
    assert_eq!(record.private_input, None);
}

on_every_system! {
    async fn restoring_many_documents_survives_the_request_and_skips_an_entry(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let (user, _) = test.user("restorer", &["view_document", "delete_document"]).await;
        let actor = test.actor(user).await;
        let archive = &test.archive;
        let trash = Trash::new(archive.clone(), MediaStore::open(&importer.path("media")).unwrap(), None, None);
        let mut ids = Vec::new();
        for _ in 0..1000 {
            let id = owned(test, user).await;
            ids.push(id);
        }
        // Put the fixture in the trash at once so the test measures the restore.
        test.sql("UPDATE depaper_documents SET deleted_at = 1767225600000000").await;
        let task = trash.start_restore(&actor, &ids).await.unwrap();
        trash.restore(&actor, &ids[..1]).await.unwrap();
        let working = importer.start().await;
        let end = importer.end_of(&task.task_id).await;
        assert_eq!(end.status, "success", "{end:?}");
        assert_eq!(end.result, json!({
            "document_count": 999,
            "left_out": [{"id": ids[0], "reason": "no_longer_in_trash"}],
        }));
        let mut connection = test.database.connection().await.unwrap();
        let left: (i64,) = connection.fetch_one(&Query::select().expr(Expr::cust("COUNT(*)"))
            .from(Alias::new("depaper_documents")).and_where(Expr::col(Alias::new("deleted_at")).is_not_null()).take()).await.unwrap();
        assert_eq!(left.0, 0);
        drop(connection);
        working.stop().await;
    }

    /// The answer to the request says nothing about the IDs, so the task has to check them.
    async fn a_restore_leaves_out_what_somebody_else_has_deleted(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let archive = &test.archive;
        let trash = Trash::new(archive.clone(), MediaStore::open(&importer.path("media")).unwrap(), None, None);
        let rights = ["view_document", "change_document", "delete_document"];
        let (anna, _) = test.user("anna", &rights).await;
        let (ben, _) = test.user("ben", &rights).await;
        let mut ids = Vec::new();
        for user in [anna, ben, ben] {
            let id = owned(test, user).await;
            ids.push(id);
        }
        // The right to change a document opens no trash of its owner.
        share(test, ids[2], anna, true).await;
        for (id, user) in ids.iter().zip([anna, ben, ben]) {
            archive.move_to_trash(&test.actor(user).await, *id).await.unwrap();
        }
        let task = trash.start_restore(&test.actor(anna).await, &ids).await.unwrap();
        let working = importer.start().await;
        let end = importer.end_of(&task.task_id).await;
        let left_out = ids[1..].iter().map(|id| json!({ "id": id, "reason": "no_longer_in_trash" }));
        let left_out: Vec<_> = left_out.collect();
        assert_eq!(end.result, json!({ "document_count": 1, "left_out": left_out }));
        assert!(archive.get::<Document>(&test.system, ids[0], false).await.is_ok());
        for id in &ids[1..] {
            let hidden = archive.get::<Document>(&test.system, *id, false).await;
            assert!(matches!(hidden, Err(Error::NotFound)), "{id}");
        }
        working.stop().await;
    }

    async fn a_queued_restore_needs_the_current_right_to_delete(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let archive = &test.archive;
        let trash = Trash::new(archive.clone(), MediaStore::open(&importer.path("media")).unwrap(), None, None);
        let (user, _) = test.user("restorer", &["view_document", "delete_document"]).await;
        let id = owned(test, user).await;
        let actor = test.actor(user).await;
        archive.move_to_trash(&actor, id).await.unwrap();
        let task = trash.start_restore(&actor, &[id]).await.unwrap();
        test.change::<depaper_core::User>(user, depaper_core::UserInput {
            permissions: Some(vec!["view_document".into()]),
            ..Default::default()
        }).await;
        let working = importer.start().await;
        let end = importer.end_of(&task.task_id).await;
        assert_eq!(end.status, "failure", "{end:?}");
        assert_eq!(end.result["error_type"], "PermissionDenied");
        assert!(matches!(archive.get::<Document>(&test.system, id, false).await, Err(Error::NotFound)));
        working.stop().await;
    }

    async fn a_task_changes_all_documents_and_tells_its_user(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let mut anna = reader(test, "anna", &EDITOR).await;
        let mut ben = reader(test, "ben", &EDITOR).await;
        let parent = test.tag("parent", None).await;
        let child = test.tag("child", Some(parent)).await;
        let ids = [owned(test, anna.user).await, owned(test, anna.user).await];
        share(test, ids[1], ben.user, false).await;
        let working = importer.start().await;

        let actor = test.actor(anna.user).await.at(Some([192, 0, 2, 7].into()));
        let selection = DocumentSelection::Ids(ids.into());
        let edit = BulkEdit { trigger: Trigger::WebUi, ..add_tag(child) };
        let task = test.archive.start_bulk_edit(&actor, &selection, &edit).await.unwrap();
        let record = importer.end_of(&task).await;
        assert_eq!(record.status, "success");
        assert_eq!((record.trigger.as_str(), record.owner), ("web_ui", Some(anna.user)));
        assert_eq!(record.result, json!({ "document_count": 2, "operation": "add_tag" }));
        assert_eq!(record.private_input, None);
        for id in ids {
            assert_eq!(tags(test, id).await, [parent, child]);
            let history = test.history(id).await;
            assert_eq!(history.len(), 1);
            assert_eq!(history[0].actor_id, Some(anna.user));
            assert_eq!(history[0].remote_address.as_deref(), Some("192.0.2.7"));
        }
        // The documents come first, so that a browser that reads them after the
        // end does not read them again.
        let changed = |heard: &[LiveMessage]| {
            let changed = heard.iter().map_while(|message| match message {
                LiveMessage::DocumentChanged { id, .. } => Some(*id),
                _ => None,
            });
            changed.collect::<Vec<_>>()
        };
        let heard = anna.heard(test).await;
        assert_eq!(changed(&heard), ids);
        assert_eq!(heard[2..], [end(&task, "add_tag", BulkEnd::Success)]);
        let heard = ben.heard(test).await;
        assert_eq!((changed(&heard), heard.len()), (vec![ids[1]], 1));

        // An empty selection is no error, and changes nothing.
        let task = start(test, anna.user, &[], &add_tag(child)).await.unwrap();
        let record = importer.end_of(&task).await;
        assert_eq!(record.result, json!({ "document_count": 0, "operation": "add_tag" }));
        assert_eq!(anna.heard(test).await, [end(&task, "add_tag", BulkEnd::Success)]);
        working.stop().await;
    }

    async fn many_documents_go_to_the_trash_in_one_step(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let all = [&EDITOR[..], &["delete_document"]].concat();
        let mut anna = reader(test, "anna", &all).await;
        let mut ben = reader(test, "ben", &EDITOR).await;
        let mut ids = Vec::new();
        for _ in 0..3 {
            ids.push(owned(test, anna.user).await);
        }
        let version = NewFile::default().insert_version(&test.database, ids[1]).await;
        share(test, ids[2], ben.user, false).await;
        let delete = BulkEdit {
            method: "delete",
            action: BulkAction::Delete,
            trigger: Trigger::WebUi,
        };
        // The rights count again when the work starts, and one document is not enough.
        let task = start(test, anna.user, &ids, &delete).await.unwrap();
        test.sql(&format!(
            "UPDATE depaper_documents SET owner_id = {} WHERE id = {}", ben.user, ids[0]
        )).await;
        anna.heard(test).await;
        ben.heard(test).await;
        let working = importer.start().await;
        let record = importer.end_of(&task).await;
        let message = format!(
            "Nothing was changed. You cannot see these documents anymore, or they are gone: {}.",
            ids[0]
        );
        is_failure(&record, "PermissionDenied", &message);
        assert_eq!(importer.document_ids().await, ids);
        test.sql(&format!(
            "UPDATE depaper_documents SET owner_id = {} WHERE id = {}", anna.user, ids[0]
        )).await;
        anna.heard(test).await;

        let task = start(test, anna.user, &ids, &delete).await.unwrap();
        let record = importer.end_of(&task).await;
        assert_eq!(record.status, "success", "{record:?}");
        assert_eq!(record.result, json!({ "document_count": 3, "operation": "delete" }));
        assert_eq!(importer.document_ids().await, [0; 0]);
        // Everybody hears of the documents that they could see, in one message.
        let gone = |heard: Vec<LiveMessage>| {
            let mut gone = Vec::new();
            for message in heard {
                if let LiveMessage::DocumentsDeleted(mut ids) = message {
                    ids.sort_unstable();
                    gone.push(ids);
                }
            }
            gone
        };
        assert_eq!(gone(anna.heard(test).await), [ids.clone()]);
        assert_eq!(gone(ben.heard(test).await), [[ids[2]]]);
        let files = MediaStore::open(&importer.path("media")).unwrap();
        let trash = Trash::new(test.archive.clone(), files, None, None);
        // They come back with their versions.
        trash.restore(&test.system, &ids).await.unwrap();
        let versions = importer.document(&test.system, ids[1]).await.versions;
        assert_eq!(versions.iter().map(|one| one.id).collect::<Vec<_>>(), [version, ids[1]]);
        working.stop().await;
    }

    async fn the_rights_count_when_the_work_starts(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let mut anna = reader(test, "anna", &EDITOR).await;
        let (ben, _) = test.user("ben", &EDITOR).await;
        let (carl, _) = test.user("carl", &EDITOR).await;
        let tag = test.tag("tag", None).await;
        let other = test.tag("other", None).await;
        let ids = [
            owned(test, anna.user).await,
            owned(test, anna.user).await,
            owned(test, anna.user).await,
            owned(test, anna.user).await,
        ];
        let [kept, trashed, taken, shown] = ids;
        let of_all = start(test, anna.user, &ids, &add_tag(tag)).await.unwrap();
        let of_one = start(test, anna.user, &[kept], &add_tag(tag)).await.unwrap();
        let of_other = start(test, anna.user, &[kept], &add_tag(other)).await.unwrap();
        let bens = owned(test, ben).await;
        let of_ben = start(test, ben, &[bens], &add_tag(tag)).await.unwrap();
        let carls = owned(test, carl).await;
        let of_carl = start(test, carl, &[carls], &add_tag(tag)).await.unwrap();

        test.archive.move_to_trash(&test.system, trashed).await.unwrap();
        test.sql(&format!(
            "UPDATE depaper_documents SET owner_id = {ben} WHERE id IN ({taken}, {shown})"
        )).await;
        share(test, shown, anna.user, false).await;
        test.sql(&format!("DELETE FROM depaper_tags WHERE id = {other}")).await;
        test.sql(&format!("UPDATE depaper_users SET is_active = FALSE WHERE id = {ben}")).await;
        test.sql(&format!("DELETE FROM depaper_user_permissions WHERE user_id = {carl}")).await;
        anna.heard(test).await;
        let working = importer.start().await;

        let message = format!(
            "Nothing was changed. You cannot see these documents anymore, or they are gone: \
             {trashed}, {taken}. Your rights for these documents do not allow this: {shown}."
        );
        is_failure(&importer.end_of(&of_all).await, "PermissionDenied", &message);
        assert_eq!(importer.end_of(&of_one).await.status, "success");
        let unknown = importer.end_of(&of_other).await;
        assert_eq!(unknown.result["error_type"], "InvalidInput");
        let unknown = unknown.message().to_owned();
        assert!(unknown.starts_with("Nothing was changed. "), "{unknown}");
        assert!(unknown.contains(&other.to_string()), "{unknown}");
        let gone = "Nothing was changed. The user who started this has no active account anymore.";
        is_failure(&importer.end_of(&of_ben).await, "PermissionDenied", gone);
        let denied = "Nothing was changed. You do not have the permission to change documents \
                      anymore.";
        is_failure(&importer.end_of(&of_carl).await, "PermissionDenied", denied);

        assert_eq!(tags(test, kept).await, [tag]);
        for id in [taken, shown, bens, carls] {
            assert_eq!(tags(test, id).await, [0; 0]);
            assert_eq!(test.history(id).await.len(), 0);
        }
        let ends: Vec<_> = anna.heard(test).await.into_iter()
            .filter(|message| matches!(message, LiveMessage::BulkOperation(_)))
            .collect();
        assert_eq!(ends, [
            end(&of_all, "add_tag", BulkEnd::Failure(message)),
            end(&of_one, "add_tag", BulkEnd::Success),
            end(&of_other, "add_tag", BulkEnd::Failure(unknown)),
        ]);
        working.stop().await;
    }

    async fn the_selection_is_the_one_of_the_request(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let (anna, _) = test.user("anna", &EDITOR).await;
        let actor = test.actor(anna).await;
        let old = test.tag("old", None).await;
        let new = test.tag("new", None).await;
        let one = NewDocument { tags: vec![old], ..Default::default() }.insert(&test.database).await;
        let two = NewDocument { tags: vec![old], ..Default::default() }.insert(&test.database).await;
        let hidden = NewDocument { tags: vec![old], owner: Some(test.user("ben", &[]).await.0), ..Default::default() };
        let hidden = hidden.insert(&test.database).await;
        let selection = |count| DocumentSelection::Matching {
            filters: vec![Document::with_any(Related::Tag, vec![old])],
            excluded: Vec::new(),
            expected_count: Some(count),
        };
        let edit = add_tag(new);
        for wrong in [1, 3] {
            let result = test.archive.start_bulk_edit(&actor, &selection(wrong), &edit).await;
            assert!(
                matches!(result, Err(Error::OtherCount { expected, found: 2 }) if expected == wrong),
                "{result:?}"
            );
        }
        let task = test.archive.start_bulk_edit(&actor, &selection(2), &edit).await.unwrap();
        // One comes, and one goes.
        let late = NewDocument { tags: vec![old], ..Default::default() }.insert(&test.database).await;
        test.sql(&format!("DELETE FROM depaper_document_tags WHERE document_id = {two}")).await;
        let working = importer.start().await;
        assert_eq!(importer.end_of(&task).await.status, "success");
        assert_eq!(tags(test, one).await, [old, new]);
        assert_eq!(tags(test, two).await, [new]);
        assert_eq!(tags(test, late).await, [old]);
        assert_eq!(tags(test, hidden).await, [old]);
        assert_eq!(importer.records().await.len(), 1);
        working.stop().await;
    }

    async fn a_wrong_request_adds_no_task(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let (anna, _) = test.user("anna", &EDITOR).await;
        let (ben, _) = test.user("ben", &["view_document"]).await;
        let tag = test.tag("tag", None).await;
        let own = owned(test, anna).await;
        let hidden = owned(test, ben).await;
        let shown = owned(test, ben).await;
        let editable = owned(test, ben).await;
        share(test, shown, anna, false).await;
        share(test, editable, anna, true).await;
        test.sql(
            "INSERT INTO depaper_custom_fields \
             (id, name, name_sort, name_fold, data_type, created_at) \
             VALUES (1, 'n', 'n', 'n', 'integer', 0), (2, 'l', 'l', 'l', 'documentlink', 0)",
        ).await;
        let fields = |id, value: Value| {
            let input = BulkInput { add_custom_fields: vec![(id, Some(value))], ..Default::default() };
            edit("modify_custom_fields", input)
        };
        let names = |result: Result<String, Error>| match result {
            Err(Error::Invalid(problems)) => problems.into_iter().map(|problem| problem.field).collect::<Vec<_>>(),
            other => panic!("{other:?}"),
        };

        // Nobody learns that the hidden one exists.
        // With all of them in one request, the answer is the one for the first two.
        for ids in [
            vec![own, 987_654],
            vec![own, hidden],
            vec![own, own],
            vec![own, shown, hidden, 987_654],
        ] {
            assert_eq!(names(start(test, anna, &ids, &add_tag(tag)).await), ["documents"]);
        }
        for wrong in [
            add_tag(987),
            fields(1, json!("abc")),
            fields(9, json!(1)),
            fields(2, json!([hidden])),
            edit("set_correspondent", BulkInput { correspondent_id: Some(Some(9)), ..Default::default() }),
            edit("set_permissions", BulkInput {
                sharing: SharingInput { owner: Some(Some(987)), grants: None },
                ..Default::default()
            }),
        ] {
            let result = start(test, anna, &[own], &wrong).await;
            assert_eq!(names(result), [Problems::WHOLE], "{wrong:?}");
        }
        let share = edit("set_permissions", BulkInput {
            sharing: SharingInput { owner: Some(None), grants: None },
            ..Default::default()
        });
        for (user, ids, wrong) in [
            (anna, [own, shown], &add_tag(tag)),
            (anna, [own, editable], &share),
            (ben, [hidden, shown], &add_tag(tag)),
        ] {
            let result = start(test, user, &ids, wrong).await;
            assert!(matches!(result, Err(Error::Forbidden(_))), "{result:?}");
        }
        // A link changes the document at its other end too.
        let result = start(test, anna, &[own], &fields(2, json!([shown]))).await;
        assert!(matches!(result, Err(Error::Forbidden(_))), "{result:?}");
        let result = test.archive.start_bulk_edit(
            &Actor::system(), &DocumentSelection::Ids(vec![own]), &add_tag(tag),
        ).await;
        assert!(matches!(result, Err(Error::Forbidden(_))), "{result:?}");
        assert_eq!(importer.records().await.len(), 0);
        for id in [own, hidden, shown, editable] {
            assert_eq!((tags(test, id).await.len(), test.history(id).await.len()), (0, 0));
        }

        start(test, anna, &[own, editable], &add_tag(tag)).await.unwrap();
        start(test, anna, &[own], &fields(2, json!([editable]))).await.unwrap();
        assert_eq!(importer.records().await.len(), 2);
    }

    /// The task goes through the database, and every part of the input has to
    /// come back as it was.
    async fn every_part_of_the_input_arrives(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let (anna, _) = test.user("anna", &EDITOR).await;
        let (ben, _) = test.user("ben", &["view_document"]).await;
        let group = test.group("group", &[]).await;
        test.sql(
            "INSERT INTO depaper_custom_fields \
             (id, name, name_sort, name_fold, data_type, created_at) \
             VALUES (1, 'a', 'a', 'a', 'integer', 0), (2, 'b', 'b', 'b', 'integer', 0), \
             (3, 'c', 'c', 'c', 'float', 0)",
        ).await;
        let mut anna_browser = browser(test, anna).await;
        let document = owned(test, anna).await;
        let working = importer.start().await;
        let run = async |method, input| {
            let task = start(test, anna, &[document], &edit(method, input)).await.unwrap();
            let record = importer.end_of(&task).await;
            assert_eq!(record.status, "success", "{record:?}");
            let found = test.archive.get::<Document>(&test.system, document, false).await.unwrap();
            let fields = found.object.custom_fields.iter();
            let fields: Vec<_> = fields.map(|field| (field.field_id, field.value.clone().map(|value| format!("{value:?}")))).collect();
            (fields, found.sharing.unwrap().owner)
        };
        let values = |values: Vec<(i64, Option<Value>)>| BulkInput { add_custom_fields: values, ..Default::default() };
        let (fields, _) = run("modify_custom_fields", values(vec![
            (1, Some(json!(5))), (2, Some(json!(6))), (3, Some(json!(0.1))),
        ])).await;
        let kept = fields[0].clone();
        assert!(kept.1.as_ref().unwrap().contains('5') && fields[2].1.as_ref().unwrap().contains("0.1"), "{fields:?}");
        // The first one keeps its value, and the second one loses it.
        let (fields, owner) = run("modify_custom_fields", BulkInput {
            remove_custom_fields: vec![3],
            ..values(vec![(1, None), (2, Some(Value::Null))])
        }).await;
        assert_eq!((fields, owner), (vec![kept, (2, None)], Some(anna)));

        let view = HoldersInput { users: Some(vec![ben]), groups: Some(vec![group]) };
        let grants = GrantsInput { view, change: HoldersInput::default() };
        let (_, owner) = run("set_permissions", BulkInput {
            sharing: SharingInput { owner: Some(Some(ben)), grants: Some(grants) },
            way: SharingWay::Add,
            ..Default::default()
        }).await;
        assert_eq!(owner, Some(anna), "the document has an owner already");
        let (_, owner) = run("set_permissions", BulkInput {
            sharing: SharingInput { owner: Some(None), grants: None },
            ..Default::default()
        }).await;
        assert_eq!(owner, None);
        let details = SharingDetails { grants: true, ..Default::default() };
        let found = test.archive.get_details::<Document>(
            &test.system, document, details, Default::default(),
        ).await.unwrap();
        assert_eq!(found.sharing.unwrap().grants.unwrap().view, holders(&[ben], &[group]));
        assert!(!anna_browser.heard(test).await.is_empty());
        working.stop().await;
    }

    /// The queue does one task after the other. So a change that fails each time
    /// must have an end, whatever the database says.
    async fn a_change_that_the_database_never_does_has_an_end(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let working = with_one_file(&importer).await;
        let test = &importer.test;
        let (anna, _) = test.user("anna", &EDITOR).await;
        let document = owned(test, anna).await;
        let kinds: &[_] = match test.database.system() {
            System::Sqlite => &[("refused", "SELECT RAISE(ABORT, 'no')")],
            System::Postgres => &[
                ("refused", "RAISE EXCEPTION 'no'"),
                ("conflict", "RAISE EXCEPTION 'no' USING ERRCODE = '40P01'"),
                ("cut", "PERFORM pg_terminate_backend(pg_backend_pid())"),
            ],
            System::MariaDb => &[
                ("refused", "SIGNAL SQLSTATE '45000'"),
                ("conflict", "SIGNAL SQLSTATE '40001' SET MYSQL_ERRNO = 1213"),
                ("cut", "KILL CONNECTION_ID()"),
            ],
        };
        let mut tasks = Vec::new();
        for (name, failure) in kinds {
            let tag = test.tag(name, None).await;
            let trigger = format!("CREATE TRIGGER {name} BEFORE INSERT ON depaper_document_tags FOR EACH ROW");
            test.sql(&match test.database.system() {
                System::Sqlite => format!("{trigger} WHEN NEW.tag_id = {tag} BEGIN {failure}; END"),
                System::Postgres => format!(
                    "CREATE FUNCTION {name}() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER AS \
                     $$ BEGIN {failure}; RETURN NEW; END $$; \
                     {trigger} WHEN (NEW.tag_id = {tag}) EXECUTE FUNCTION {name}()"
                ),
                System::MariaDb => format!("{trigger} IF NEW.tag_id = {tag} THEN {failure}; END IF"),
            }).await;
            tasks.push((*name, start(test, anna, &[document], &add_tag(tag)).await.unwrap()));
        }
        let good = test.tag("good", None).await;
        // A row that nobody can read. The other databases refuse such a value.
        if test.database.system() == System::Sqlite {
            let broken = owned(test, anna).await;
            test.sql(&format!(
                "UPDATE depaper_documents SET created = 'no date' WHERE id = {broken}"
            )).await;
            tasks.push(("unreadable", start(test, anna, &[broken], &add_tag(good)).await.unwrap()));
        }
        let last = start(test, anna, &[document], &add_tag(good)).await.unwrap();
        let import = working.consume(&importer.file("short.txt", b"text")).await;
        for (name, task) in tasks {
            let message = match name {
                "cut" => "Nothing was changed. The database closes the connection at this change. \
                          The log of the server has the reason.",
                _ => "Nothing was changed. The log of the server has the reason.",
            };
            is_failure(&importer.end_of(&task).await, "DatabaseError", message);
        }
        assert_eq!(importer.end_of(&last).await.status, "success");
        let import = importer.end_of(&import).await;
        assert_eq!(import.status, "success", "{import:?}");
        assert_eq!(tags(test, document).await, [good]);
        assert_eq!(test.history(document).await.len(), 1);
        working.stop().await;
    }

    /// Kills the server again and again during its work.
    async fn a_killed_server_leaves_all_or_nothing(database: TestDatabase) {
        let settings = write_database(&database.settings);
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let (anna, _) = test.user("anna", &EDITOR).await;
        let tag = test.tag("tag", None).await;
        let mut ids = Vec::new();
        for _ in 0..MANY {
            ids.push(owned(test, anna).await);
        }
        let (mut has_tag, mut changes) = (false, 0);
        let (mut interrupted, mut done) = (0, 0);
        let mut latest = Duration::from_millis(400);
        let begin = Instant::now();
        while interrupted < 5 || done < 3 {
            assert!(begin.elapsed() < Duration::from_mins(4), "{interrupted} and {done}");
            let input = match has_tag {
                false => BulkInput { add_tags: vec![tag], ..Default::default() },
                true => BulkInput { remove_tags: vec![tag], ..Default::default() },
            };
            let task = start(test, anna, &ids, &edit("modify_tags", input)).await.unwrap();
            let mut server = Server::start(&json!({
                "folder": importer.folder.path(),
                "database": settings,
            }));
            while importer.record(&task).await.status == "pending" {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            let moment = uuid::Uuid::new_v4().as_u128() % latest.as_micros();
            tokio::time::sleep(Duration::from_micros(moment as u64)).await;
            server.kill();
            // The database server ends the transaction of the dead one a moment
            // later. The next server closes the record.
            let mut next = Server::start(&json!({
                "folder": importer.folder.path(),
                "database": settings,
            }));
            let record = importer.end_of(&task).await;
            next.kill();
            match record.status.as_str() {
                "success" => {
                    has_tag = !has_tag;
                    changes += MANY as i64;
                    done += 1;
                    latest = (latest / 2).max(Duration::from_millis(2));
                }
                _ => {
                    let message = "The server ended during this task. Nothing was changed.";
                    is_failure(&record, "ServerEnded", message);
                    interrupted += 1;
                    latest = latest * 5 / 4;
                }
            }
            let expected = if has_tag { MANY as i64 } else { 0 };
            assert_eq!(count(&test.database, "depaper_document_tags").await, expected);
            assert_eq!(count(&test.database, "depaper_history_entries").await, changes);
        }
    }
}

/// The documents of these tests have no files. An import is refused if the
/// archive has documents and none of their files. So the first document of the
/// archive is one with a file.
async fn with_one_file(importer: &Importer) -> Working {
    let working = importer.start().await;
    let first = working.consume(&importer.file("first.txt", b"first")).await;
    assert_eq!(importer.end_of(&first).await.status, "success");
    working
}

/// The request with the text is below the limit. The change is above it, because
/// the table has the text twice.
#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn a_value_that_is_too_long_for_mariadb_does_not_stop_the_queue() {
    let importer = Importer::new(TestDatabase::create(System::MariaDb).await).await;
    let working = with_one_file(&importer).await;
    let test = &importer.test;
    let (anna, _) = test.user("anna", &EDITOR).await;
    let document = owned(test, anna).await;
    test.sql(
        "INSERT INTO depaper_custom_fields \
         (id, name, name_sort, name_fold, data_type, created_at) \
         VALUES (1, 'text', 'text', 'text', 'longtext', 0)",
    )
    .await;
    let limit = Query::select()
        .expr(Expr::cust("CAST(@@max_allowed_packet AS SIGNED)"))
        .take();
    let mut connection = test.database.connection().await.unwrap();
    let (limit,): (i64,) = connection.fetch_one(&limit).await.unwrap();
    drop(connection);
    let text = "word ".repeat(usize::try_from(limit).unwrap() * 11 / 20 / 5);
    let input = BulkInput {
        add_custom_fields: vec![(1, Some(json!(text)))],
        ..Default::default()
    };
    let long = edit("modify_custom_fields", input);
    let long = start(test, anna, &[document], &long).await.unwrap();
    let next = working.consume(&importer.file("short.txt", b"text")).await;
    let record = importer.end_of(&long).await;
    assert_eq!(record.status, "failure");
    let message = record.message();
    assert!(
        message.starts_with("Nothing was changed. ")
            && message.contains("max_allowed_packet")
            && message.contains(&limit.to_string()),
        "{message}"
    );
    let next = importer.end_of(&next).await;
    assert_eq!(next.status, "success", "{next:?}");
    assert_eq!(test.history(document).await.len(), 0);
    working.stop().await;
}

async fn count(database: &Database, table: &str) -> i64 {
    let rows = Query::select()
        .expr(Expr::cust("COUNT(*)"))
        .from(Alias::new(table))
        .take();
    let mut connection = database.connection().await.unwrap();
    let (count,): (i64,) = connection.fetch_one(&rows).await.unwrap();
    count
}

/// Without the settings it is an empty test.
#[tokio::test(flavor = "multi_thread")]
async fn server_process() {
    let Some(server) = server_settings() else {
        return;
    };
    let folder = Path::new(server["folder"].as_str().unwrap());
    let database = read_database(&server["database"]);
    let archive = Archive::new(Database::connect(&database).await.unwrap());
    let time = Duration::from_secs(60);
    let imports = open(archive, folder, &programs(), &settings(), time);
    let limits = Limits {
        at_once: 1,
        time,
        patience: Patience {
            own_lock: Duration::from_millis(3500),
            other_lock: Duration::from_millis(4000),
            stop: Duration::from_millis(500),
        },
    };
    let queue = imports.queue(limits, Jobs::default()).await.unwrap();
    queue.run(std::future::pending()).await;
}
