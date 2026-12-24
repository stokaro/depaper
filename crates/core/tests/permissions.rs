//! Who may see, change and delete an object, on every supported system.

mod common;

use common::{Test, TestDatabase, all_of, everything, grants, holders, input, named, owned_by};
use depaper_core::{
    Access, Action, Actor, Allowed, DocumentType, Error, Filter, GrantsInput, HoldersInput, Kind,
    LabelInput, Object, Order, Page, Right, Selection, SharingDetails, SharingInput, User,
    UserInput, Written,
};

/// What a user or a group got for one object. The last two come only from an
/// old installation.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Grant {
    Nothing,
    View,
    Change,
    Delete,
    ChangeWithoutView,
}

const GRANTS: [Grant; 5] = [
    Grant::Nothing,
    Grant::View,
    Grant::Change,
    Grant::Delete,
    Grant::ChangeWithoutView,
];

impl Grant {
    fn allows(self, access: Access) -> bool {
        match access {
            Access::See => matches!(self, Self::View | Self::Change | Self::Delete),
            Access::Change => self == Self::Change,
            Access::Delete => self == Self::Delete,
            Access::Share => false,
        }
    }

    fn insert(self, table: &str, holder: &str, holder_id: i64, object: i64) -> Option<String> {
        let (view, change, delete) = match self {
            Self::Nothing => return None,
            Self::View => (true, false, false),
            Self::Change => (true, true, false),
            Self::Delete => (true, false, true),
            Self::ChangeWithoutView => (false, true, false),
        };
        Some(format!(
            "INSERT INTO {table} (object_kind, object_id, {holder}, can_view, can_change, \
             can_delete) VALUES ('document_type', {object}, {holder_id}, {view}, {change}, \
             {delete})"
        ))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Owner {
    Nobody,
    Reader,
    SomebodyElse,
}

/// One object of the table in #27.
#[derive(Clone, Copy, Debug)]
struct Case {
    id: i64,
    owner: Owner,
    to_user: Grant,
    to_group: Grant,
}

impl Case {
    /// The table of the issue, in other words than the query of the server.
    fn allows(self, access: Access, is_superuser: bool, is_member: bool) -> bool {
        is_superuser
            || self.owner != Owner::SomebodyElse
            || self.to_user.allows(access)
            || is_member && self.to_group.allows(access)
    }
}

const RIGHTS: [&str; 4] = [
    "view_documenttype",
    "add_documenttype",
    "change_documenttype",
    "delete_documenttype",
];

fn is_missing<T>(result: &Result<T, Error>) -> bool {
    matches!(result, Err(Error::NotFound))
}

fn is_forbidden<T>(result: &Result<T, Error>) -> bool {
    matches!(result, Err(Error::Forbidden(_)))
}

/// All combinations of owner, grant for the user and grant for a group.
async fn cases(test: &Test, reader: i64, other: i64, group: i64) -> Vec<Case> {
    let mut cases = Vec::new();
    for (owner, owner_id) in [
        (Owner::Nobody, None),
        (Owner::Reader, Some(reader)),
        (Owner::SomebodyElse, Some(other)),
    ] {
        for to_user in GRANTS {
            for to_group in GRANTS {
                let name = format!("{owner:?} {to_user:?} {to_group:?}");
                let id = test.document_type(&name, owned_by(owner_id)).await;
                let statements = [
                    to_user.insert("depaper_object_user_grants", "user_id", reader, id),
                    to_group.insert("depaper_object_group_grants", "group_id", group, id),
                ];
                for statement in statements.iter().flatten() {
                    test.sql(statement).await;
                }
                cases.push(Case {
                    id,
                    owner,
                    to_user,
                    to_group,
                });
            }
        }
    }
    cases
}

/// Compares everything that the actor can ask for with the expected answers.
async fn compare(test: &Test, actor: &Actor, cases: &[Case], is_superuser: bool, is_member: bool) {
    let archive = &test.archive;
    let list = archive
        .list(actor, everything::<DocumentType>())
        .await
        .unwrap();
    let allowed = |access: Access| -> Vec<i64> {
        let cases = cases.iter();
        let allowed = cases.filter(|case| case.allows(access, is_superuser, is_member));
        allowed.map(|case| case.id).collect()
    };
    let visible = allowed(Access::See);
    assert_eq!(list.count, visible.len() as u64);
    assert_eq!(list.all_ids.as_ref(), Some(&visible));
    let ids: Vec<_> = list.objects.iter().map(|found| found.object.id()).collect();
    assert_eq!(ids, visible);
    for found in &list.objects {
        let case = cases.iter().find(|case| case.id == found.object.id());
        let case = case.unwrap();
        let may = |access| case.allows(access, is_superuser, is_member);
        let sharing = found.sharing.as_ref().unwrap();
        assert_eq!(sharing.may_change, may(Access::Change), "{case:?}");
        let expected = Allowed {
            see: true,
            change: may(Access::Change),
            delete: may(Access::Delete),
            share: may(Access::Share),
        };
        assert_eq!(sharing.access, Some(expected), "{case:?}");
    }

    for case in cases {
        let may = |access| case.allows(access, is_superuser, is_member);
        let one = archive.get::<DocumentType>(actor, case.id, false).await;
        assert_eq!(one.is_ok(), may(Access::See), "{case:?}");
        assert!(one.is_ok() || is_missing(&one), "{case:?}");

        let opened = archive.open::<DocumentType>(actor, case.id).await;
        if !may(Access::See) {
            assert!(is_missing(&opened), "{case:?}");
            let deleted = archive.delete::<DocumentType>(actor, case.id).await;
            assert!(is_missing(&deleted), "{case:?}");
            continue;
        }
        assert_eq!(opened.is_ok(), may(Access::Change), "{case:?}");
        let Ok(opened) = opened else {
            assert!(is_forbidden(&opened), "{case:?}");
            continue;
        };
        // The current grants, so that a success changes nothing.
        let found = archive.get::<DocumentType>(actor, case.id, true).await;
        let current = found.unwrap().sharing.unwrap().grants.unwrap();
        let sharing = SharingInput {
            owner: None,
            grants: Some(input(&current)),
        };
        let shared = opened
            .save(Default::default(), sharing, Default::default())
            .await;
        assert_eq!(shared.is_ok(), may(Access::Share), "{case:?}");
        assert!(shared.is_ok() || is_forbidden(&shared), "{case:?}");
    }

    let mut connection = test.database.connection().await.unwrap();
    for access in [Access::See, Access::Change, Access::Delete, Access::Share] {
        let kind = Kind::DocumentType;
        let allowed = allowed(access);
        let all = actor.require_all(&mut connection, access, kind, &allowed);
        assert!(all.await.is_ok(), "{access:?}");
        for case in cases {
            let ids = [&allowed[..], &[case.id]].concat();
            let result = actor.require_all(&mut connection, access, kind, &ids).await;
            match (
                case.allows(Access::See, is_superuser, is_member),
                case.allows(access, is_superuser, is_member),
            ) {
                (false, _) => assert!(is_missing(&result), "{access:?} {case:?}"),
                (true, false) => assert!(is_forbidden(&result), "{access:?} {case:?}"),
                (true, true) => assert!(result.is_ok(), "{access:?} {case:?}"),
            }
        }
    }
}

on_every_system! {
    async fn the_rule_is_the_same_for_every_question(test: TestDatabase) {
        let test = Test::new(test).await;
        let (reader, _) = test.user("reader", &RIGHTS).await;
        let (other, _) = test.user("other", &RIGHTS).await;
        let (superuser, _) = test.user("superuser", &[]).await;
        let superuser_input = UserInput { is_superuser: Some(true), ..Default::default() };
        test.change::<User>(superuser, superuser_input).await;
        let group = test.group("team", &[]).await;
        let cases = cases(&test, reader, other, group).await;
        assert_eq!(cases.len(), 75);

        compare(&test, &test.actor(reader).await, &cases, false, false).await;
        test.join(reader, &[group]).await;
        let member = test.actor(reader).await;
        compare(&test, &member, &cases, false, true).await;
        // The right ends with the membership, also for an actor that a
        // running request holds.
        test.join(reader, &[]).await;
        compare(&test, &member, &cases, false, false).await;
        compare(&test, &test.actor(superuser).await, &cases, true, false).await;
        compare(&test, &Actor::system(), &cases, true, false).await;

        for case in &cases {
            let result = test.archive.delete::<DocumentType>(&member, case.id).await;
            assert_eq!(result.is_ok(), case.allows(Access::Delete, false, false), "{case:?}");
        }
        let left = test.archive.list(&Actor::system(), everything::<DocumentType>()).await.unwrap();
        let expected: Vec<_> = cases
            .iter()
            .filter(|case| !case.allows(Access::Delete, false, false))
            .map(|case| case.id)
            .collect();
        assert_eq!(left.all_ids.unwrap(), expected);
    }

    async fn a_global_permission_is_needed_for_each_action(test: TestDatabase) {
        let test = Test::new(test).await;
        let archive = &test.archive;
        for missing in Action::ALL {
            let code = Right::To(missing, Kind::DocumentType).code();
            let rights: Vec<_> = RIGHTS.into_iter().filter(|right| *right != code).collect();
            let (user, _) = test.user(&format!("no-{missing:?}"), &rights).await;
            let actor = test.actor(user).await;
            // The owner needs the global permission too.
            let id = test.document_type(&code, owned_by(Some(user))).await;

            let view = missing != Action::View;
            let list = archive.list(&actor, everything::<DocumentType>()).await;
            assert_eq!(list.is_ok(), view);
            assert!(view || is_forbidden(&list));
            if let Ok(list) = list {
                let own = list.objects.iter().find(|found| found.object.id() == id);
                let expected = Allowed {
                    see: true,
                    change: missing != Action::Change,
                    delete: missing != Action::Delete,
                    share: missing != Action::Change,
                };
                assert_eq!(own.unwrap().sharing.as_ref().unwrap().access, Some(expected));
            }
            // A missing object is no different.
            for id in [id, 999] {
                let one = archive.get::<DocumentType>(&actor, id, false).await;
                assert_eq!(is_forbidden(&one), !view);
                let opened = archive.open::<DocumentType>(&actor, id).await;
                assert_eq!(is_forbidden(&opened), missing == Action::Change);
            }
            if missing != Action::Change {
                let opened = archive.open::<DocumentType>(&actor, id).await.unwrap();
                let saved = opened.save(Default::default(), Default::default(), SharingDetails::GRANTS).await;
                assert_eq!(saved.unwrap().shown().is_some(), view);
            }
            let created = archive
                .create::<DocumentType>(&actor, named(&format!("new {code}")), Default::default())
                .await;
            assert_eq!(is_forbidden(&created), missing == Action::Add);
            if missing != Action::Add {
                assert_eq!(created.unwrap().shown().is_some(), view);
            }
            let deleted = archive.delete::<DocumentType>(&actor, id).await;
            assert_eq!(is_forbidden(&deleted), missing == Action::Delete);
        }
    }

    async fn the_rights_of_groups_add_up_until_the_user_leaves(test: TestDatabase) {
        let test = Test::new(test).await;
        let (user, _) = test.user("anna", &["view_tag"]).await;
        let first = test.group("first", &["view_documenttype"]).await;
        let second = test.group("second", &["add_documenttype", "view_tag"]).await;
        assert_eq!(test.actor(user).await.codes(), ["view_tag"]);
        test.join(user, &[first, second]).await;
        assert_eq!(
            test.actor(user).await.codes(),
            ["add_documenttype", "view_documenttype", "view_tag"]
        );
        test.join(user, &[second]).await;
        assert_eq!(test.actor(user).await.codes(), ["add_documenttype", "view_tag"]);
    }

    async fn a_change_of_grants_keeps_what_it_does_not_name(test: TestDatabase) {
        let test = Test::new(test).await;
        let (owner, _) = test.user("owner", &RIGHTS).await;
        let (one, _) = test.user("one", &RIGHTS).await;
        let (two, _) = test.user("two", &RIGHTS).await;
        let group = test.group("team", &[]).await;
        let actor = test.actor(owner).await;
        let id = test.document_type("Invoice", owned_by(Some(owner))).await;
        let change = async |grants: GrantsInput| {
            let opened = test.archive.open::<DocumentType>(&actor, id).await.unwrap();
            let sharing = SharingInput { owner: None, grants: Some(grants) };
            let saved = opened.save(Default::default(), sharing, SharingDetails::GRANTS).await;
            saved.map(|saved| saved.shown().unwrap().sharing.unwrap().grants.unwrap())
        };

        let to_view = GrantsInput { view: all_of(&holders(&[one], &[group])), ..Default::default() };
        let expected = grants(holders(&[one], &[group]), holders(&[], &[]));
        assert_eq!(change(to_view).await.unwrap(), expected);

        // The right to change contains the right to see.
        let users = HoldersInput { users: Some(vec![two]), groups: None };
        let to_change = GrantsInput { change: users, ..Default::default() };
        let expected = grants(holders(&[one, two], &[group]), holders(&[two], &[]));
        assert_eq!(change(to_change).await.unwrap(), expected);
        assert_eq!(change(GrantsInput::default()).await.unwrap(), expected);

        // Nobody can change an object without seeing it.
        let nobody = HoldersInput { users: Some(vec![]), groups: None };
        let hidden = GrantsInput { view: nobody, ..Default::default() };
        let expected = grants(holders(&[], &[group]), holders(&[], &[]));
        assert_eq!(change(hidden).await.unwrap(), expected);
        let as_two = test.actor(two).await;
        let hidden = test.archive.open::<DocumentType>(&as_two, id).await;
        assert!(is_missing(&hidden));

        for wrong in [
            holders(&[one, one], &[]),
            holders(&[999], &[]),
            holders(&[], &[999]),
            holders(&[], &[group, group]),
        ] {
            let wrong = GrantsInput { view: all_of(&wrong), ..Default::default() };
            let Err(Error::Invalid(problems)) = change(wrong).await else {
                panic!("the wrong grants were accepted");
            };
            let fields: Vec<_> = problems.into_iter().map(|problem| problem.field).collect();
            assert_eq!(fields, ["set_permissions"]);
            let found = test.archive.get::<DocumentType>(&actor, id, true).await.unwrap();
            assert_eq!(found.sharing.unwrap().grants, Some(expected.clone()));
        }
    }

    async fn only_the_owner_gives_an_object_away(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &RIGHTS).await;
        let (bert, _) = test.user("bert", &RIGHTS).await;
        let (as_anna, as_bert) = (test.actor(anna).await, test.actor(bert).await);
        let sharing = SharingInput {
            owner: None,
            grants: Some(input(&grants(holders(&[], &[]), holders(&[bert], &[])))),
        };
        let created = test.archive.create::<DocumentType>(&as_anna, named("Invoice"), sharing).await;
        let found = created.unwrap().shown().unwrap();
        assert_eq!(found.sharing.unwrap().owner, Some(anna));
        let id = found.object.id();

        let give = async |actor: &Actor, owner| {
            let opened = test.archive.open::<DocumentType>(actor, id).await?;
            opened.save(named("Bill"), owned_by(owner), Default::default()).await
        };
        for owner in [None, Some(bert)] {
            assert!(is_forbidden(&give(&as_bert, owner).await));
        }
        // The whole request had no effect.
        let found = test.archive.get::<DocumentType>(&as_bert, id, false).await.unwrap();
        assert_eq!(found.object.label.name, "Invoice");
        // The same owner is no change.
        let same = give(&as_bert, Some(anna)).await.unwrap().shown().unwrap();
        assert_eq!(same.object.label.name, "Bill");
        let Err(Error::Invalid(_)) = give(&as_anna, Some(999)).await else {
            panic!("an unknown owner was accepted");
        };
        assert!(give(&as_anna, None).await.is_ok());
        assert!(give(&as_bert, Some(bert)).await.is_ok());
        assert!(is_missing(&give(&as_anna, None).await));
    }

    async fn a_user_with_objects_cannot_be_deleted(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &RIGHTS).await;
        let (bert, _) = test.user("bert", &RIGHTS).await;
        let system = Actor::system();
        let first = test.document_type("Invoice", owned_by(Some(anna))).await;
        let second = test.document_type("Letter", owned_by(Some(anna))).await;
        // A document in the trash can come back.
        test.sql(&insert_document(1, first, &anna.to_string(), "5")).await;
        let delete = async || test.archive.delete::<User>(&system, anna).await;
        let refused = delete().await;
        let Err(Error::Invalid(problems)) = &refused else {
            panic!("{refused:?}");
        };
        let message = problems.to_string();
        assert!(message.contains(": document (1), document type (2)."), "{message}");
        let found = test.archive.get::<DocumentType>(&system, first, false).await.unwrap();
        assert_eq!(found.sharing.unwrap().owner, Some(anna));

        test.sql("DELETE FROM depaper_documents").await;
        for id in [first, second] {
            let opened = test.archive.open::<DocumentType>(&system, id).await.unwrap();
            let given = opened.save(Default::default(), owned_by(Some(bert)), Default::default());
            given.await.unwrap();
        }
        delete().await.unwrap();
        assert!(is_missing(&test.archive.get::<User>(&system, anna, false).await));
    }

    async fn the_records_of_a_deleted_user_stay_private(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &[]).await;
        let (bert, _) = test.user("bert", &[]).await;
        for statement in [
            "INSERT INTO depaper_mail_accounts (id, name, imap_server, imap_security, username, \
             password, is_token, character_set, account_type, owner_id) \
             VALUES (1, 'a', 'a', 1, 'a', 'a', FALSE, 'a', 1, BERT)",
            "INSERT INTO depaper_mail_rules (id, account_id, name, position, is_enabled, folder, \
             maximum_age_days, attachment_type, consumption_scope, pdf_layout, action, \
             assign_title_from, assign_correspondent_from, assign_owner_from_rule, \
             stop_processing, owner_id) \
             VALUES (1, 1, 'a', 1, TRUE, 'a', 1, 1, 1, 1, 1, 1, 1, TRUE, FALSE, BERT)",
            "INSERT INTO depaper_processed_mails (id, rule_id, folder, uid, subject, received_at, \
             processed_at, status, owner_id) VALUES (1, 1, 'a', '1', 'a', 1, 1, 'a', ANNA)",
            "INSERT INTO depaper_tasks (id, task_id, kind, trigger_source, status, created_at, \
             input, attempt, is_acknowledged, owner_id) \
             VALUES (1, 'a', 'a', 'a', 'a', 1, '{}', 1, FALSE, ANNA)",
        ] {
            let statement = statement.replace("ANNA", &anna.to_string());
            test.sql(&statement.replace("BERT", &bert.to_string())).await;
        }
        let system = Actor::system();
        // Nobody could get the task.
        let refused = test.archive.delete::<User>(&system, anna).await;
        let is_right = matches!(&refused, Err(Error::Invalid(problems))
            if problems.to_string().contains(": task (1)."));
        assert!(is_right, "{refused:?}");

        let (boss, _) = test.user("boss", &[]).await;
        let to_superuser = UserInput { is_superuser: Some(true), ..Default::default() };
        test.change::<User>(boss, to_superuser).await;
        test.archive.delete::<User>(&system, anna).await.unwrap();
        for (table, owner) in [("depaper_tasks", boss), ("depaper_processed_mails", bert)] {
            assert_eq!(test.owners(table).await, [Some(owner)], "{table}");
        }
    }

    async fn a_note_has_the_rights_of_its_document(test: TestDatabase) {
        let test = Test::new(test).await;
        let codes = ["view_note", "change_note", "view_document", "change_document"];
        let (anna, _) = test.user("anna", &codes).await;
        let (bert, _) = test.user("bert", &codes).await;
        let (reader, _) = test.user("reader", &codes[..3]).await;
        let (blind, _) = test.user("blind", &codes[..2]).await;
        let id = test.document_type("Invoice", owned_by(None)).await;
        for (document, owner, deleted) in
            [(1, "NULL", "NULL"), (2, &*anna.to_string(), "NULL"), (3, "NULL", "5")]
        {
            test.sql(&insert_document(document, id, owner, deleted)).await;
            let note = "INSERT INTO depaper_notes (id, document_id, created_at, format, content)";
            test.sql(&format!("{note} VALUES ({document}, {document}, 1, 'plain', 'a')")).await;
        }
        let mut connection = test.database.connection().await.unwrap();
        for (user, seen, changed) in [
            (Some(anna), &[1, 2][..], &[1, 2][..]),
            (Some(bert), &[1], &[1]),
            (Some(reader), &[1], &[]),
            (Some(blind), &[], &[]),
            (None, &[1, 2], &[1, 2]),
        ] {
            let actor = match user {
                Some(user) => test.actor(user).await,
                None => Actor::system(),
            };
            for note in [1, 2, 3] {
                for (access, allowed) in [(Access::See, seen), (Access::Change, changed)] {
                    let ids = [note];
                    let result = actor.require_all(&mut connection, access, Kind::Note, &ids);
                    let is_ok = result.await.is_ok();
                    assert_eq!(is_ok, allowed.contains(&note), "{actor:?} {access:?} {note}");
                }
            }
        }
    }

    async fn nobody_can_use_a_kind_without_a_rule(test: TestDatabase) {
        let test = Test::new(test).await;
        test.sql(
            "INSERT INTO depaper_history_entries (id, object_kind, object_id, action, \
             recorded_at, changes) VALUES (1, 'document', 1, 'create', 1, '{}')",
        )
        .await;
        let mut connection = test.database.connection().await.unwrap();
        let system = Actor::system();
        let found = system.require_all(&mut connection, Access::See, Kind::HistoryEntry, &[1]).await;
        assert!(is_missing(&found));
    }

    async fn a_deleted_object_leaves_no_rights_behind(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &RIGHTS).await;
        let sharing = SharingInput {
            owner: Some(None),
            grants: Some(input(&grants(holders(&[anna], &[]), holders(&[], &[])))),
        };
        let id = test.document_type("Invoice", sharing).await;
        test.archive.delete::<DocumentType>(&Actor::system(), id).await.unwrap();
        let mut connection = test.database.connection().await.unwrap();
        let count = depaper_database::sea_query::Query::select()
            .expr(depaper_database::sea_query::Expr::cust("COUNT(*)"))
            .from("depaper_object_user_grants")
            .take();
        let (count,): (i64,) = connection.fetch_one(&count).await.unwrap();
        assert_eq!(count, 0);
    }

    async fn a_name_is_unique_for_each_owner(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &RIGHTS).await;
        let actor = test.actor(anna).await;
        let create = async |name: &str, owner| {
            let input = named(name);
            test.archive.create::<DocumentType>(&actor, input, owned_by(owner)).await
        };
        for owner in [None, Some(anna)] {
            create("Invoice", owner).await.unwrap();
            create("invoice", owner).await.unwrap();
            let Err(Error::Invalid(problems)) = create("Invoice", owner).await else {
                panic!("the name was accepted twice");
            };
            let fields: Vec<_> = problems.into_iter().map(|problem| problem.field).collect();
            assert_eq!(fields, ["error"]);
        }
    }

    async fn a_list_has_pages_an_order_and_filters(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &RIGHTS).await;
        let (bert, _) = test.user("bert", &RIGHTS).await;
        let as_bert = test.actor(bert).await;
        for name in ["Übel", "a_b", "über 100%", "axb", "Zebra", "überall!"] {
            test.document_type(name, owned_by(None)).await;
        }
        test.document_type("über hidden", owned_by(Some(anna))).await;
        let names = async |order: Vec<Order<DocumentType>>, filters: Vec<Filter<DocumentType>>, page| {
            let selection = Selection {
                filters,
                order,
                page,
                page_size: 4,
                with_all_ids: true,
                is_top: false,
                sharing: SharingDetails::default(),
                details: (),
            };
            let list = test.archive.list(&as_bert, selection).await?;
            assert_eq!(list.count, list.all_ids.unwrap().len() as u64);
            let names = list.objects.into_iter().map(|found| found.object.label.name);
            Ok::<_, Error>(names.collect::<Vec<_>>())
        };
        let by_name = || vec![DocumentType::BY_NAME];
        let first = names(by_name(), vec![], Page::Number(1)).await.unwrap();
        assert_eq!(first, ["a_b", "axb", "Übel", "über 100%"]);
        let last = names(by_name(), vec![], Page::Last).await.unwrap();
        assert_eq!(last, ["überall!", "Zebra"]);
        assert!(is_missing(&names(by_name(), vec![], Page::Number(3)).await));
        assert!(is_missing(&names(by_name(), vec![], Page::Number(0)).await));
        let reverse = vec![DocumentType::BY_NAME.descending()];
        assert_eq!(names(reverse, vec![], Page::Last).await.unwrap(), ["axb", "a_b"]);

        use depaper_core::TextMatch::{Contains, EndsWith, Is, StartsWith};
        for (text, expected) in [
            (Contains("ÜBER".into()), &["über 100%", "überall!"][..]),
            (Contains("_".into()), &["a_b"]),
            (Contains("%".into()), &["über 100%"]),
            (EndsWith("!".into()), &["überall!"]),
            (StartsWith("A".into()), &["a_b", "axb"]),
            (Is("zebra".into()), &["Zebra"]),
            (Is("ubel".into()), &[]),
            (Contains("\0".into()), &[]),
            (Contains("x".repeat(100_000)), &[]),
        ] {
            let filters = vec![DocumentType::with_name(text.clone())];
            let found = names(by_name(), filters, Page::Number(1)).await.unwrap();
            assert_eq!(found, expected, "{text:?}");
        }
        let many = (0..100_000).collect();
        let found = names(by_name(), vec![Filter::ids(many)], Page::Last).await.unwrap();
        assert_eq!(found, ["überall!", "Zebra"]);
    }

    async fn a_count_contains_only_documents_that_the_reader_sees(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &["view_documenttype", "view_document"]).await;
        let (bert, _) = test.user("bert", &["view_documenttype", "view_document"]).await;
        let (without, _) = test.user("without", &["view_documenttype"]).await;
        let id = test.document_type("Invoice", owned_by(None)).await;
        let empty = test.document_type("Letter", owned_by(None)).await;
        for (document, owner, deleted) in [
            (1, "NULL".to_owned(), "NULL"),
            (2, anna.to_string(), "NULL"),
            (3, anna.to_string(), "NULL"),
            (4, "NULL".to_owned(), "5"),
        ] {
            test.sql(&insert_document(document, id, &owner, deleted)).await;
        }
        let shared = Grant::View.insert("depaper_object_user_grants", "user_id", bert, 2).unwrap();
        test.sql(&shared.replace("document_type", "document")).await;
        for (user, expected) in [(anna, 3), (bert, 2), (without, 0)] {
            let actor = test.actor(user).await;
            let selection = Selection {
                order: vec![DocumentType::BY_DOCUMENT_COUNT.descending(), DocumentType::BY_NAME],
                ..everything()
            };
            let list = test.archive.list(&actor, selection).await.unwrap();
            assert_eq!(list.all_ids.unwrap(), [id, empty]);
            let counts: Vec<_> =
                list.objects.iter().map(|found| found.object.document_count).collect();
            assert_eq!(counts, [expected, 0], "user {user}");
        }
    }

    async fn a_row_that_nobody_can_see_is_missing_in_every_question(test: TestDatabase) {
        let test = Test::new(test).await;
        let codes = ["view_document", "change_document", "view_user", "change_user"];
        let (anna, _) = test.user("anna", &codes).await;
        let (hidden, _) = test.user("hidden", &[]).await;
        let internal = "UPDATE depaper_users SET is_internal = TRUE WHERE username = 'hidden'";
        test.sql(internal).await;
        let document_type = test.document_type("Invoice", owned_by(None)).await;
        test.sql(&insert_document(1, document_type, "NULL", "NULL")).await;
        test.sql(&insert_document(2, document_type, "NULL", "5")).await;
        let mut connection = test.database.connection().await.unwrap();
        for actor in [test.actor(anna).await, Actor::system()] {
            for access in [Access::See, Access::Change] {
                let mut ask = async |kind, id| {
                    actor.require_all(&mut connection, access, kind, &[id]).await
                };
                assert!(ask(Kind::Document, 1).await.is_ok(), "{access:?}");
                assert!(is_missing(&ask(Kind::Document, 2).await), "{access:?}");
                assert!(ask(Kind::User, anna).await.is_ok(), "{access:?}");
                assert!(is_missing(&ask(Kind::User, hidden).await), "{access:?}");
            }
        }
    }

    async fn a_deleted_user_does_not_disturb_other_changes(test: TestDatabase) {
        let test = Test::new(test).await;
        let kept = test.document_type("Kept", owned_by(None)).await;
        for round in 0..10 {
            let (user, _) = test.user(&format!("user{round}"), &[]).await;
            let archive = &test.archive;
            let create = async |number: i32| {
                let name = format!("{round} {number}");
                let created = archive.create(&test.system, named(&name), owned_by(Some(user)));
                created.await.map(|_: Written<DocumentType>| ())
            };
            let share = async || {
                let opened = archive.open::<DocumentType>(&test.system, kept).await?;
                let users = HoldersInput { users: Some(vec![user]), groups: None };
                let grants = GrantsInput { view: users.clone(), change: users };
                let sharing = SharingInput { owner: None, grants: Some(grants) };
                opened.save(LabelInput::default(), sharing, Default::default()).await.map(|_| ())
            };
            let (deleted, one, two, three, four) = tokio::join!(
                archive.delete::<User>(&test.system, user),
                create(1),
                share(),
                create(2),
                share(),
            );
            // Before the deletion they succeed, and after it the user is
            // missing.
            for result in [&one, &two, &three, &four] {
                let is_fine = matches!(result, Ok(()) | Err(Error::Invalid(_)));
                assert!(is_fine, "{result:?}");
            }
            // A new object before the deletion stops it. In no case an object
            // loses its owner.
            let has_object = one.is_ok() || three.is_ok();
            let is_fine = matches!((&deleted, has_object), (Ok(()), false) | (Err(Error::Invalid(_)), true));
            assert!(is_fine, "{deleted:?} {one:?} {three:?}");
            let left = archive.get::<DocumentType>(&test.system, kept, true).await.unwrap();
            let grants = left.sharing.unwrap().grants.unwrap();
            assert!(deleted.is_err() || !grants.view.users.contains(&user), "{grants:?}");
            let owners = test.owners("depaper_document_types").await;
            assert_eq!(owners.iter().filter(|owner| owner.is_none()).count(), 1);
        }
    }

    async fn two_changes_at_the_same_moment_both_count(test: TestDatabase) {
        let test = Test::new(test).await;
        let id = test.document_type("0", owned_by(None)).await;
        let system = Actor::system();
        let rename = async |name: String| {
            let opened = test.archive.open::<DocumentType>(&system, id).await?;
            opened.save(named(&name), SharingInput::default(), Default::default()).await
        };
        let to_match = async |text: &str| {
            let opened = test.archive.open::<DocumentType>(&system, id).await?;
            let input = depaper_core::LabelInput {
                match_text: Some(text.into()),
                ..Default::default()
            };
            opened.save(input, SharingInput::default(), Default::default()).await
        };
        for round in 1..10 {
            let text = round.to_string();
            let (one, other) = tokio::join!(rename(text.clone()), to_match(&text));
            one.unwrap();
            other.unwrap();
            let found = test.archive.get::<DocumentType>(&system, id, false).await.unwrap();
            assert_eq!(found.object.label.name, text);
            assert_eq!(found.object.label.match_text, text);
        }
    }
}

/// A document with only the values that a count needs.
fn insert_document(id: i64, document_type: i64, owner: &str, deleted: &str) -> String {
    format!(
        "INSERT INTO depaper_documents (id, title, title_sort, title_fold, created, added_at, \
         modified_at, current_file_id, last_version_number, document_type_id, owner_id, deleted_at) \
         VALUES ({id}, 'a', 'a', 'a', '2026-01-02', 0, 0, {id}, 1, {document_type}, {owner}, {deleted})"
    )
}
