//! Users and groups, on every supported system. The main point: somebody who
//! manages accounts must not get more rights by that.

mod common;

use common::{Test, TestDatabase, everything, grants, holders, input, owned_by, random_password};
use depaper_core::{
    Actor, Editable, Error, Found, Group, GroupInput, Holders, NewPassword, SharingInput, User,
    UserInput,
};

fn is_forbidden<T>(result: &Result<T, Error>) -> bool {
    matches!(result, Err(Error::Forbidden(_)))
}

fn fields<T>(result: Result<T, Error>) -> Vec<&'static str> {
    match result {
        Err(Error::Invalid(problems)) => problems.into_iter().map(|one| one.field).collect(),
        Err(error) => panic!("{error}"),
        Ok(_) => panic!("the input was accepted"),
    }
}

async fn save<T: Editable>(
    test: &Test,
    actor: &Actor,
    id: i64,
    input: T::Input,
) -> Result<Found<T>, Error> {
    let opened = test.archive.open::<T>(actor, id).await?;
    let saved = opened
        .save(input, Default::default(), Default::default())
        .await?;
    Ok(saved.shown().expect("the actor may see accounts"))
}

fn codes(codes: &[&str]) -> Option<Vec<String>> {
    Some(codes.iter().map(ToString::to_string).collect())
}

fn password() -> Option<NewPassword> {
    Some(NewPassword::new(random_password()))
}

/// What an account has that somebody wants to use through a manager.
#[derive(Clone, Copy, Debug)]
enum Case {
    OwnObject,
    SharedWithUser,
    SharedWithGroup,
    /// The manager is in the group, but the account itself may do more.
    MoreInTheSameGroup,
    SameGroup,
    OwnerIsTheManager,
    NoOwner,
}

const MANAGER: [&str; 9] = [
    "view_user",
    "add_user",
    "change_user",
    "delete_user",
    "view_group",
    "add_group",
    "change_group",
    "delete_group",
    "view_tag",
];

on_every_system! {
    async fn a_user_shows_direct_and_inherited_permissions(test: TestDatabase) {
        let test = Test::new(test).await;
        let system = Actor::system();
        let team = test.group("team", &["view_tag", "view_logentry", "add_token"]).await;
        let (anna, _) = test.user("anna", &["view_document", "add_tag", "view_document"]).await;
        test.join(anna, &[team, team]).await;
        let user = test.archive.get::<User>(&system, anna, false).await.unwrap().object;
        assert_eq!(user.permissions, ["view_document", "add_tag"]);
        assert_eq!(user.groups, [team]);
        assert_eq!(
            user.inherited_permissions,
            ["auditlog.view_logentry", "authtoken.add_token", "documents.view_tag"]
        );
        assert!(!user.has_second_factor && user.is_active);

        let input = UserInput { is_superuser: Some(true), ..Default::default() };
        let user = save::<User>(&test, &system, anna, input).await.unwrap().object;
        assert_eq!(user.inherited_permissions.len(), 178);

        // A code without a meaning in Depaper stays with an unchanged list.
        let group = test.archive.get::<Group>(&system, team, false).await.unwrap().object;
        let input = GroupInput {
            name: Some("crew".into()),
            permissions: Some(group.permissions.clone()),
        };
        let changed = save::<Group>(&test, &system, team, input).await.unwrap().object;
        assert_eq!((changed.name.as_str(), &changed.permissions), ("crew", &group.permissions));

        test.archive.delete::<Group>(&system, team).await.unwrap();
        let user = test.archive.get::<User>(&system, anna, false).await.unwrap().object;
        assert_eq!(user.groups, [0; 0]);
    }

    async fn wrong_values_name_their_field(test: TestDatabase) {
        let test = Test::new(test).await;
        let system = Actor::system();
        let (anna, old) = test.user("anna", &[]).await;
        let name = |name: &str| UserInput { username: Some(name.into()), ..Default::default() };
        let first_name = &old[..12];
        let secret = |text: String| UserInput {
            username: Some("ben".into()),
            first_name: Some(first_name.into()),
            password: Some(NewPassword::new(text)),
            ..Default::default()
        };
        for (input, field) in [
            (UserInput::default(), "username"),
            (name("a b"), "username"),
            (name(""), "username"),
            (name("anna"), "username"),
            (UserInput { permissions: codes(&["fly"]), ..name("ben") }, "user_permissions"),
            (UserInput { groups: Some(vec![999]), ..name("ben") }, "groups"),
            (secret(old[..7].into()), "password"),
            (secret(format!("{first_name}!1")), "password"),
        ] {
            let result = test.archive.create::<User>(&system, input, Default::default()).await;
            assert_eq!(fields(result), [field]);
        }
        let input = GroupInput { name: Some("team".into()), permissions: codes(&["fly", "view_tag"]) };
        let result = test.archive.create::<Group>(&system, input, Default::default()).await;
        assert_eq!(fields(result), ["permissions"]);
        let group = test.group("team", &[]).await;
        test.group("crew", &[]).await;
        let input = GroupInput { name: Some("crew".into()), permissions: None };
        assert_eq!(fields(save::<Group>(&test, &system, group, input).await), ["name"]);

        assert!(test.password_is_right("anna", &old).await);
        // Without a password, nobody can sign in with one.
        test.create::<User>(name("carl")).await;
        let empty = String::new();
        assert!(!test.password_is_right("carl", &empty).await);
        assert!(!test.password_is_right("carl", &old).await);
        assert!(anna > 0);
    }

    async fn nobody_becomes_a_superuser_by_managing_accounts(test: TestDatabase) {
        let test = Test::new(test).await;
        let (root, _) = test.user("root", &[]).await;
        let input = UserInput { is_superuser: Some(true), ..Default::default() };
        test.change::<User>(root, input).await;
        let (manager, _) = test.user("manager", &MANAGER).await;
        let (plain, _) = test.user("plain", &["view_tag"]).await;
        let (strong, _) = test.user("strong", &["delete_document"]).await;
        let powers = test.group("powers", &["delete_document"]).await;
        let own = test.group("own", &["view_tag"]).await;
        let actor = test.actor(manager).await;

        let superuser = || UserInput { is_superuser: Some(true), ..Default::default() };
        let staff = || UserInput { is_staff: Some(true), ..Default::default() };
        let named = |name: &str| UserInput { first_name: Some(name.into()), ..Default::default() };
        let gives = |given: &[&str]| UserInput { permissions: codes(given), ..Default::default() };
        let joins = |group| UserInput { groups: Some(vec![group]), ..Default::default() };
        let secret = || UserInput { password: password(), ..Default::default() };
        let mail = || UserInput { email: Some("m@example.org".into()), ..Default::default() };
        for (id, input) in [
            (manager, superuser()),
            (manager, staff()),
            (manager, gives(&["delete_document"])),
            (manager, joins(powers)),
            (root, named("Root")),
            (root, secret()),
            (strong, secret()),
            (strong, mail()),
        ] {
            let before = test.archive.get::<User>(&actor, id, false).await.unwrap().object;
            assert!(is_forbidden(&save::<User>(&test, &actor, id, input).await));
            let after = test.archive.get::<User>(&actor, id, false).await.unwrap().object;
            assert_eq!(format!("{before:?}"), format!("{after:?}"));
        }
        let new = UserInput { username: Some("new".into()), ..staff() };
        let created = test.archive.create::<User>(&actor, new, Default::default()).await;
        assert!(is_forbidden(&created));
        assert!(is_forbidden(&test.archive.delete::<User>(&actor, root).await));
        let input = GroupInput { name: None, permissions: codes(&["view_tag", "delete_document"]) };
        assert!(is_forbidden(&save::<Group>(&test, &actor, own, input).await));
        let input = GroupInput { name: Some("new".into()), permissions: codes(&["view_token"]) };
        let created = test.archive.create::<Group>(&actor, input, Default::default()).await;
        assert!(is_forbidden(&created));

        // The same values are no change, and the rest is the work of a manager.
        let same = UserInput { is_superuser: Some(false), is_staff: Some(false), ..secret() };
        for (id, input) in [
            (plain, same),
            (plain, joins(own)),
            (plain, gives(&["view_user"])),
            (strong, named("Strong")),
            (strong, gives(&["delete_document", "view_tag"])),
            (strong, gives(&[])),
        ] {
            save::<User>(&test, &actor, id, input).await.unwrap();
        }
        test.archive.delete::<User>(&actor, plain).await.unwrap();
    }

    /// A trusted proxy names the user, so the name of a strong account is a way
    /// into it. An account that nobody can use has no rights to give.
    async fn nobody_gets_the_place_of_a_stronger_account(test: TestDatabase) {
        let test = Test::new(test).await;
        let (manager, _) = test.user("manager", &MANAGER).await;
        let (plain, _) = test.user("plain", &["view_tag"]).await;
        let (strong, _) = test.user("strong", &["delete_document"]).await;
        let (staff, _) = test.user("staff", &[]).await;
        test.change::<User>(staff, UserInput { is_staff: Some(true), ..Default::default() }).await;
        let (owner, _) = test.user("owner", &[]).await;
        test.document_type("Private", owned_by(Some(owner))).await;
        let (member, _) = test.user("member", &[]).await;
        let powers = test.group("powers", &["delete_document"]).await;
        test.join(member, &[powers]).await;
        let actor = test.actor(manager).await;

        let active = |is_active| UserInput { is_active: Some(is_active), ..Default::default() };
        let named = |name: String| UserInput { username: Some(name), ..Default::default() };
        for (id, has_more) in
            [(plain, false), (strong, true), (staff, true), (owner, true), (member, true)]
        {
            let renamed = save::<User>(&test, &actor, id, named(format!("other{id}"))).await;
            assert_eq!(is_forbidden(&renamed), has_more, "{id}");
            // Fewer rights are always possible.
            save::<User>(&test, &actor, id, active(false)).await.unwrap();
            let returned = save::<User>(&test, &actor, id, active(true)).await;
            assert_eq!(is_forbidden(&returned), has_more, "{id}");
            let user = test.archive.get::<User>(&actor, id, false).await.unwrap().object;
            assert_eq!(user.is_active, !has_more, "{id}");
        }
        let own = save::<User>(&test, &actor, manager, named("me".into())).await;
        assert_eq!(own.unwrap().object.username, "me");
    }

    async fn an_active_superuser_always_remains(test: TestDatabase) {
        let test = Test::new(test).await;
        let superuser = |is_superuser| UserInput {
            is_superuser: Some(is_superuser),
            ..Default::default()
        };
        let active = |is_active| UserInput { is_active: Some(is_active), ..Default::default() };
        let mut users = Vec::new();
        for name in ["one", "two", "sleeper", "hidden"] {
            let (id, _) = test.user(name, &[]).await;
            test.change::<User>(id, superuser(true)).await;
            users.push(id);
        }
        let [one, two, sleeper, hidden] = users[..] else { unreachable!() };
        test.change::<User>(sleeper, active(false)).await;
        test.sql(&format!("UPDATE depaper_users SET is_internal = TRUE WHERE id = {hidden}")).await;
        let actor = test.actor(one).await;
        test.archive.delete::<User>(&actor, two).await.unwrap();

        // The own account and the server itself make no difference.
        for actor in [&actor, &test.system] {
            let result = save::<User>(&test, actor, one, superuser(false)).await;
            assert_eq!(fields(result), ["is_superuser"]);
            let result = save::<User>(&test, actor, one, active(false)).await;
            assert_eq!(fields(result), ["is_active"]);
            assert_eq!(fields(test.archive.delete::<User>(actor, one).await), ["error"]);
        }
        let both = UserInput { is_superuser: Some(false), ..active(false) };
        assert_eq!(fields(save::<User>(&test, &actor, one, both).await), ["is_superuser"]);
        // Other changes of this account are fine, and so are the others.
        let rename = UserInput { username: Some("first".into()), ..Default::default() };
        save::<User>(&test, &actor, one, rename).await.unwrap();
        save::<User>(&test, &actor, sleeper, superuser(false)).await.unwrap();
        save::<User>(&test, &actor, sleeper, superuser(true)).await.unwrap();
        save::<User>(&test, &actor, sleeper, active(true)).await.unwrap();
        save::<User>(&test, &actor, one, superuser(false)).await.unwrap();
    }

    async fn two_superusers_cannot_remove_each_other(test: TestDatabase) {
        let test = Test::new(test).await;
        let superuser = UserInput { is_superuser: Some(true), ..Default::default() };
        let (one, _) = test.user("one", &[]).await;
        let (two, _) = test.user("two", &[]).await;
        for round in 0..15 {
            for id in [one, two] {
                test.change::<User>(id, superuser.clone()).await;
            }
            let (first, second) = (test.actor(one).await, test.actor(two).await);
            let change = || match round % 3 {
                0 => UserInput { is_superuser: Some(false), ..Default::default() },
                _ => UserInput { is_active: Some(false), ..Default::default() },
            };
            let (left, right) = tokio::join!(
                save::<User>(&test, &first, two, change()),
                save::<User>(&test, &second, one, change()),
            );
            assert_eq!([&left, &right].iter().filter(|result| result.is_ok()).count(), 1);
            for id in [one, two] {
                let active = UserInput { is_active: Some(true), ..Default::default() };
                test.change::<User>(id, active).await;
            }
        }
    }

    async fn a_manager_of_accounts_reaches_no_object_of_others(test: TestDatabase) {
        let test = Test::new(test).await;
        let (manager, _) = test.user("manager", &MANAGER).await;
        let (other, _) = test.user("other", &[]).await;
        let nobody = Holders::default;
        for (number, case) in [
            Case::OwnObject,
            Case::SharedWithUser,
            Case::SharedWithGroup,
            Case::MoreInTheSameGroup,
            Case::SameGroup,
            Case::OwnerIsTheManager,
            Case::NoOwner,
        ].into_iter().enumerate() {
            let (boss, _) = test.user(&format!("boss{number}"), &["delete_document"]).await;
            let team = test.group(&format!("team{number}"), &[]).await;
            test.join(boss, &[team]).await;
            let is_member = matches!(case, Case::SameGroup | Case::MoreInTheSameGroup);
            test.join(manager, is_member.then_some(team).as_slice()).await;
            let owner = match case {
                Case::OwnObject => Some(boss),
                Case::OwnerIsTheManager => Some(manager),
                Case::NoOwner => None,
                _ => Some(other),
            };
            let (view, change) = match case {
                Case::OwnObject | Case::NoOwner => (nobody(), nobody()),
                Case::SharedWithUser => (holders(&[boss], &[]), nobody()),
                Case::MoreInTheSameGroup => (holders(&[], &[team]), holders(&[boss], &[])),
                _ => (holders(&[], &[team]), nobody()),
            };
            let sharing = SharingInput {
                owner: Some(owner),
                grants: Some(input(&grants(view, change))),
            };
            test.document_type(&format!("Type {number}"), sharing).await;

            let actor = test.actor(manager).await;
            // Without this, the global permission alone would decide.
            let fewer = UserInput { permissions: codes(&[]), ..Default::default() };
            save::<User>(&test, &actor, boss, fewer).await.unwrap();
            let is_fine = matches!(case, Case::SameGroup | Case::OwnerIsTheManager | Case::NoOwner);
            let secret = UserInput { password: password(), ..Default::default() };
            let mail = UserInput { email: Some("m@example.org".into()), ..Default::default() };
            for change in [secret, mail] {
                let result = save::<User>(&test, &actor, boss, change).await;
                assert_eq!(result.is_ok(), is_fine, "{case:?}");
                assert!(result.is_ok() || is_forbidden(&result), "{case:?}");
            }

            let may_join = !matches!(case, Case::SharedWithGroup);
            let joins = || UserInput { groups: Some(vec![team]), ..Default::default() };
            let new = UserInput { username: Some(format!("new{number}")), ..joins() };
            let created = test.archive.create::<User>(&actor, new, Default::default()).await;
            let joined = save::<User>(&test, &actor, manager, joins()).await;
            for result in [created.map(|_| ()), joined.map(|_| ())] {
                assert_eq!(result.is_ok(), may_join, "{case:?}");
                assert!(result.is_ok() || is_forbidden(&result), "{case:?}");
            }
            // The own password is never a question of these rights.
            let secret = UserInput { password: password(), ..Default::default() };
            save::<User>(&test, &actor, manager, secret).await.unwrap();
        }
    }

    async fn the_accounts_of_the_old_installation_stay_hidden(test: TestDatabase) {
        let test = Test::new(test).await;
        let system = Actor::system();
        let (consumer, _) = test.user("consumer", &[]).await;
        let (anna, _) = test.user("anna", &[]).await;
        test.sql(&format!("UPDATE depaper_users SET is_internal = TRUE WHERE id = {consumer}")).await;
        let list = test.archive.list(&system, everything::<User>()).await.unwrap();
        assert_eq!((list.count, list.all_ids), (1, Some(vec![anna])));
        for result in [
            test.archive.get::<User>(&system, consumer, false).await.map(drop),
            save::<User>(&test, &system, consumer, UserInput::default()).await.map(drop),
            test.archive.delete::<User>(&system, consumer).await,
        ] {
            assert!(matches!(result, Err(Error::NotFound)));
        }
    }
}
