//! From a password, a token or a session to an actor, on every supported
//! system.

mod common;
#[path = "common/log.rs"]
mod log;

use std::time::{Duration, Instant};

use common::app::{App, RecoveryCodes};
use common::{NewDocument, Test, TestDatabase, old_hash, random_password};
use depaper_core::{
    Actor, Archive, CodeCheck, FirstAdministrator, NewAdministrator, NewPassword, PasswordCheck,
    SharingInput, User, UserInput,
};
use depaper_database::sea_query::{Alias, Expr, ExprTrait, LockType, Query};
use depaper_database::{System, Transaction};
use log::Log;
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};

async fn check(test: &Test, name: &str, password: &str) -> PasswordCheck {
    let check = test.archive.check_password(name, password, None);
    check.await.unwrap()
}

async fn is_right(test: &Test, name: &str, password: &str) -> bool {
    matches!(check(test, name, password).await, PasswordCheck::Right(_))
}

/// The start of a stored password, see docs/decisions/passwords.md.
const NEW_FORM: &str = "$argon2id$v=19$m=65536,t=3,p=1$";

const HOUR: Duration = Duration::from_secs(60 * 60);

async fn start_session(test: &Test, user: i64, seconds: u64) -> String {
    let actor = test.actor(user).await;
    let session = test
        .archive
        .start_session(&actor, Duration::from_secs(seconds));
    session.await.unwrap().unwrap()
}

/// Gives the right password of a user with an authenticator app, and returns
/// the key for the second step.
async fn first_step(test: &Test, name: &str, password: &str) -> String {
    let PasswordCheck::NeedsCode(user) = check(test, name, password).await else {
        panic!("the code is not needed");
    };
    let key = test.archive.start_second_step(&user).await;
    key.unwrap().unwrap()
}

async fn second_step(test: &Test, key: &str, code: &str) -> CodeCheck {
    let check = test.archive.finish_second_step(key, code, HOUR);
    check.await.unwrap()
}

async fn waits(test: &Test, key: &str) -> bool {
    test.archive.second_step(key).await.unwrap().is_some()
}

on_every_system! {
    async fn a_provider_group_name_is_set_by_an_administrator(test: TestDatabase) {
        use depaper_core::{Group, GroupInput, SharingDetails};
        let test = Test::new(test).await;
        let (id, _) = test.user("anna", &["view_group", "change_group"]).await;
        let editor = test.actor(id).await;
        let team = test.group("team", &["view_tag"]).await;
        let rename = async |archive: &Archive, actor: &Actor, name: &str| {
            let group = archive.open::<Group>(actor, team).await.unwrap();
            let input = GroupInput { name: Some(name.into()), permissions: None };
            group.save(input, SharingInput::default(), SharingDetails::default()).await.is_ok()
        };
        assert!(rename(&test.archive, &editor, "staff").await);
        let archive = test.archive.clone().with_provider_groups(true);
        assert!(rename(&archive, &editor, "staff").await);
        assert!(!rename(&archive, &editor, "team").await);
        assert!(rename(&archive, &Actor::system(), "team").await);
    }

    async fn a_provider_waits_for_the_code_before_changing_roles(test: TestDatabase) {
        use depaper_core::{ProviderIdentity, ProviderRules};

        let test = Test::new(test).await;
        let archive = test.archive.clone().with_secret_key(&random_password());
        let (user, _) = test.user("anna", &[]).await;
        let actor = test.actor(user).await;
        let app = App::turn_on(&test, user).await;
        let groups = ["staff".to_owned()];
        let identity = ProviderIdentity {
            provider: "mill", subject: "id-1", name: None, groups: &groups, satisfies_mfa: false,
        };
        let rules = ProviderRules { staff_group: Some("staff"), ..Default::default() };
        assert!(archive.link_provider(&actor, identity).await.unwrap());
        let start = async || {
            let PasswordCheck::NeedsCode(step) = archive.provider_sign_in(identity, rules).await.unwrap() else {
                panic!("an authenticator code must be required");
            };
            archive.start_second_step(&step).await.unwrap().unwrap()
        };
        let key = start().await;
        archive.end_second_step(&key).await.unwrap();
        assert!(!test.actor(user).await.is_staff());
        let key = start().await;
        let link = archive.profile(&actor).await.unwrap().links[0].id;
        archive.unlink(&actor, link, true, &["mill"]).await.unwrap();
        assert!(matches!(archive.finish_second_step(&key, &app.code(0), HOUR).await.unwrap(), CodeCheck::Over));
        assert!(!test.actor(user).await.is_staff());
        assert!(archive.link_provider(&actor, identity).await.unwrap());
        let key = start().await;
        let code = async |value: &str| archive.finish_second_step(&key, value, HOUR).await.unwrap();
        assert!(matches!(code("wrong").await, CodeCheck::Wrong));
        assert!(!test.actor(user).await.is_staff());
        let CodeCheck::Right(key) = code(&app.code(0)).await else { panic!("no session") };
        assert!(archive.by_session(&key).await.unwrap().unwrap().is_staff());
    }

    async fn a_provider_refreshes_the_rights_of_the_linked_account(test: TestDatabase) {
        use depaper_core::{ProviderIdentity, ProviderRules};

        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &[]).await;
        let team = test.group("team", &["view_tag"]).await;
        let local = test.group("local", &["change_tag"]).await;
        test.change::<User>(anna, UserInput { groups: Some(vec![local]), ..Default::default() }).await;
        test.sql(&format!(
            "INSERT INTO depaper_social_accounts (user_id, provider, provider_uid, details, linked_at) \
             VALUES ({anna}, 'mill', '001', '{{}}', 0)"
        )).await;
        let groups = ["team", "unknown", "team", "leaders"].map(String::from);
        let mut identity = ProviderIdentity {
            provider: "mill", subject: "001", name: Some("Alice"), groups: &groups, satisfies_mfa: false,
        };
        let mut rules = ProviderRules {
            sync_groups: true, superuser_group: Some("admins"), staff_group: Some("leaders"),
        };
        let check = async |identity, rules| test.archive.provider_sign_in(identity, rules).await.unwrap();
        for other in [
            ProviderIdentity { provider: "oak", ..identity },
            ProviderIdentity { subject: "1", ..identity },
            ProviderIdentity { subject: "001 ", ..identity },
        ] {
            assert!(matches!(check(other, rules).await, PasswordCheck::Wrong));
        }
        let PasswordCheck::Right(actor) = check(identity, rules).await else { panic!("no sign-in") };
        assert_eq!(actor.user_id(), Some(anna));
        assert!(actor.is_staff() && !actor.is_superuser());
        assert_eq!(actor.codes(), ["view_tag"]);
        assert_eq!(test.archive.own_account(&actor).await.unwrap().groups, [team]);
        test.change::<User>(anna, UserInput { groups: Some(vec![local]), ..Default::default() }).await;
        let PasswordCheck::Right(actor) = check(identity, rules).await else { panic!("no sign-in") };
        assert_eq!(test.archive.own_account(&actor).await.unwrap().groups, [team]);

        let admins = ["admins".to_owned()];
        identity.groups = &admins;
        rules.sync_groups = false;
        let PasswordCheck::Right(actor) = check(identity, rules).await else { panic!("no sign-in") };
        assert!(actor.is_staff() && actor.is_superuser());
        assert_eq!(test.archive.own_account(&actor).await.unwrap().groups, [team]);

        let log = Log::start();
        identity.groups = &[];
        rules.sync_groups = true;
        let PasswordCheck::Right(actor) = check(identity, rules).await else { panic!("no sign-in") };
        assert!(!actor.is_staff() && !actor.is_superuser());
        assert!(test.archive.own_account(&actor).await.unwrap().groups.is_empty());
        assert_eq!(log.lines("createsuperuser").len(), 1);
        test.change::<User>(anna, UserInput { is_active: Some(false), ..Default::default() }).await;
        assert!(matches!(check(identity, rules).await, PasswordCheck::Inactive));
    }

    async fn a_provider_link_belongs_to_one_account_and_obeys_the_second_step(test: TestDatabase) {
        use depaper_core::{ProviderIdentity, ProviderRules};

        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &[]).await;
        let (ben, _) = test.user("ben", &[]).await;
        let actor = test.actor(anna).await;
        let other = test.actor(ben).await;
        let mut identity = ProviderIdentity {
            provider: "mill", subject: "3", name: Some("Pat"), groups: &[], satisfies_mfa: false,
        };
        let rules = ProviderRules::default();
        let archive = &test.archive;
        let (a, b) = tokio::join!(archive.link_provider(&actor, identity), archive.link_provider(&other, identity));
        let linked = [a.unwrap(), b.unwrap()];
        assert_ne!(linked[0], linked[1]);
        let user = if linked[0] { anna } else { ben };
        App::turn_on(&test, user).await;
        let sign_in = async |person| archive.provider_sign_in(person, rules).await.unwrap();
        assert!(matches!(sign_in(identity).await, PasswordCheck::NeedsCode(_)));
        identity.satisfies_mfa = true;
        let PasswordCheck::Right(known) = sign_in(identity).await else { panic!("no sign-in") };
        assert_eq!(known.user_id(), Some(user));
        let links = archive.profile(&known).await.unwrap().links;
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].name, "Pat");
        archive.unlink(&known, links[0].id, true, &["mill"]).await.unwrap();
        assert!(matches!(sign_in(identity).await, PasswordCheck::Wrong));
    }

    async fn a_password_gives_the_actor_of_the_account(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, password) = test.user("anna", &["view_tag"]).await;
        let PasswordCheck::Right(actor) = check(&test, "anna", &password).await else {
            panic!("the password was refused");
        };
        assert_eq!((actor.user_id(), actor.is_superuser()), (Some(anna), false));
        assert!(is_right(&test, "Anna", &password).await);
        let empty = String::new();
        for (name, password) in [
            ("anna", &password[1..]),
            ("anna", &empty),
            ("nobody", &password),
            ("", &password),
            ("an\0na", &password),
        ] {
            assert!(matches!(check(&test, name, password).await, PasswordCheck::Wrong));
        }

        // Two accounts whose names differ in case only: the name must be exact.
        let (other, _) = test.user("ANNA", &[]).await;
        assert!(is_right(&test, "anna", &password).await);
        assert!(!is_right(&test, "Anna", &password).await);
        test.archive.delete::<User>(&Actor::system(), other).await.unwrap();

        // An account from an old installation that nobody can sign in with.
        test.sql("UPDATE depaper_users SET is_internal = TRUE").await;
        assert!(!is_right(&test, "anna", &password).await);
    }

    async fn an_inactive_user_has_no_way_in(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, password) = test.user("anna", &["view_tag"]).await;
        // The last superuser could not lose the account.
        let (other, _) = test.user("other", &[]).await;
        for user in [anna, other] {
            let superuser = UserInput { is_superuser: Some(true), ..Default::default() };
            test.change::<User>(user, superuser).await;
        }
        let archive = &test.archive;
        let token = archive.token_of(anna).await.unwrap();
        let session = start_session(&test, anna, 60).await;
        assert!(archive.by_token(&token).await.unwrap().is_some());
        assert!(archive.by_session(&session).await.unwrap().is_some());

        let active = |is_active| UserInput { is_active: Some(is_active), ..Default::default() };
        test.change::<User>(anna, active(false)).await;
        assert!(matches!(check(&test, "anna", &password).await, PasswordCheck::Inactive));
        // Only somebody who knows the password learns about the account.
        assert!(matches!(check(&test, "anna", "wrong").await, PasswordCheck::Wrong));
        assert!(archive.by_token(&token).await.unwrap().is_none());
        assert!(archive.by_session(&session).await.unwrap().is_none());

        // The token is for all devices and stays. The sessions are over.
        test.change::<User>(anna, active(true)).await;
        assert!(archive.by_token(&token).await.unwrap().is_some());
        assert!(archive.by_session(&session).await.unwrap().is_none());
    }

    async fn a_user_has_one_token(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &[]).await;
        let token = async || test.archive.token_of(anna).await.unwrap();
        let (one, other) = tokio::join!(token(), token());
        assert_eq!((&one, one.len()), (&other, 40));
        assert_eq!(token().await, one);
        for wrong in [&one[1..], "", &one.to_uppercase()] {
            assert!(test.archive.by_token(wrong).await.unwrap().is_none(), "{wrong}");
        }
    }

    async fn a_provider_step_follows_the_browser_only_once(test: TestDatabase) {
        let test = Test::new(test).await;
        let key = random_password();
        let here = Archive::new(test.database.clone()).with_secret_key(&key);
        let there = Archive::new(test.database.clone()).with_secret_key(&key);
        let proof = depaper_core::Secret::new(random_password().repeat(4096));
        let start = async || here.start_provider_step("mill:one", &proof).await.unwrap();
        let cookie = start().await;
        let read = Query::select()
            .columns(["key_hash", "details"].map(Alias::new))
            .from(Alias::new("depaper_provider_sign_ins"))
            .take();
        let stored: (String, String) = test.database.connection().await.unwrap().fetch_one(&read).await.unwrap();
        assert_ne!(stored.0, cookie);
        assert!(stored.1.starts_with("sealed:") && !stored.1.contains(proof.expose()));
        assert!(there.by_session(&cookie).await.unwrap().is_none());
        assert!(there.take_provider_step(&cookie, "mill:two").await.unwrap().is_none());
        let (one, other) = tokio::join!(
            here.take_provider_step(&cookie, "mill:one"),
            there.take_provider_step(&cookie, "mill:one")
        );
        let answers = [one.unwrap(), other.unwrap()];
        let mut found = answers.iter().flatten();
        assert_eq!(found.next().unwrap().expose(), proof.expose());
        assert!(found.next().is_none());
        assert!(there.take_provider_step(&cookie, "mill:one").await.unwrap().is_none());

        let cookie = start().await;
        let expire = Query::update()
            .table(Alias::new("depaper_provider_sign_ins"))
            .value(Alias::new("expires_at"), 0_i64)
            .take();
        test.database.writer().await.unwrap().execute(&expire).await.unwrap();
        assert!(there.take_provider_step(&cookie, "mill:one").await.unwrap().is_none());
        there.remove_expired_sessions().await.unwrap();
        assert!(test.database.connection().await.unwrap().fetch_optional::<(String, String)>(&read).await.unwrap().is_none());
    }

    async fn only_a_current_app_session_can_issue_a_token(test: TestDatabase) {
        use depaper_core::LoginClient::App;
        let test = Test::new(test).await;
        let archive = &test.archive;
        let (anna, _) = test.user("anna", &[]).await;
        let actor = test.actor(anna).await;
        let begin = async || archive.start_client_session(App,&actor,HOUR,None).await.unwrap().unwrap();
        let key = begin().await;
        let cookie = start_session(&test,anna,60).await;
        assert!(archive.token_for_app(&actor,&cookie).await.unwrap().is_none());
        assert!(archive.token_for_app(&actor,&key).await.unwrap().is_some());
        archive.end_client_session(App,&key).await.unwrap();
        assert!(archive.token_for_app(&actor,&key).await.unwrap().is_none());
        let next = begin().await;
        let password = Some(NewPassword::new(random_password()));
        test.change::<User>(anna, UserInput { password, ..Default::default() }).await;
        let current = test.actor(anna).await;
        assert!(archive.token_for_app(&current,&next).await.unwrap().is_none());
        assert!(archive.client_session(App,&next).await.unwrap().is_none());
    }

    async fn a_session_ends(test: TestDatabase) {
        let test = Test::new(test).await;
        let archive = &test.archive;
        let (anna, _) = test.user("anna", &[]).await;
        let is_open = async |key: &str| archive.by_session(key).await.unwrap().is_some();
        let one = start_session(&test, anna, 60).await;
        let other = start_session(&test, anna, 60).await;
        let old = start_session(&test, anna, 0).await;
        assert!(one != other);
        assert!(is_open(&one).await && is_open(&other).await);
        assert!(!is_open(&old).await && !is_open("").await);
        archive.end_session(&one).await.unwrap();
        assert!(!is_open(&one).await && is_open(&other).await);
        assert_eq!(archive.remove_expired_sessions().await.unwrap(), 1);
        assert!(is_open(&other).await);

        // A new password ends all sessions, another name does not.
        let input = UserInput { first_name: Some("Anna".into()), ..Default::default() };
        test.change::<User>(anna, input).await;
        assert!(is_open(&other).await);
        let password = Some(NewPassword::new(random_password()));
        test.change::<User>(anna, UserInput { password, ..Default::default() }).await;
        assert!(!is_open(&other).await);
    }

    async fn somebody_at_the_server_replaces_a_password(test: TestDatabase) {
        let test = Test::new(test).await;
        let archive = &test.archive;
        let (anna, old) = test.user("anna", &["view_tag"]).await;
        let session = start_session(&test, anna, 60).await;
        // The name works as in a sign-in.
        let found = archive.user_named("Anna").await.unwrap().unwrap();
        assert_eq!((found.id, found.username.as_str()), (anna, "anna"));
        assert!(archive.user_named("ben").await.unwrap().is_none());

        // The rules do not count: the person has confirmed a weak password.
        let new = &random_password()[..5];
        archive.replace_password(anna, new.into()).await.unwrap();
        assert!(is_right(&test, "anna", new).await);
        assert!(!is_right(&test, "anna", &old).await);
        assert!(archive.by_session(&session).await.unwrap().is_none());
        let user = archive.get::<User>(&Actor::system(), anna, false).await.unwrap();
        assert_eq!(user.object.permissions, ["view_tag"]);
    }

    async fn another_secret_key_ends_the_sessions(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, password) = test.user("anna", &[]).await;
        let (key, other_key) = (random_password(), random_password());
        let with_key = |key: &str| Archive::new(test.database.clone()).with_secret_key(key);
        let actor = test.actor(anna).await;
        let session = with_key(&key).start_session(&actor, HOUR).await.unwrap().unwrap();
        let is_open = async |key: &str| {
            with_key(key).by_session(&session).await.unwrap().is_some()
        };
        assert!(is_open(&key).await);
        assert!(!is_open(&other_key).await);
        let token = test.archive.token_of(anna).await.unwrap();
        assert!(with_key(&other_key).by_token(&token).await.unwrap().is_some());
        assert!(is_right(&test, "anna", &password).await);
    }

    async fn no_session_starts_with_a_password_that_has_changed(test: TestDatabase) {
        let test = Test::new(test).await;
        let archive = &test.archive;
        let (anna, _) = test.user("anna", &[]).await;
        let before = test.actor(anna).await;
        let input = UserInput {
            password: Some(NewPassword::new(random_password())),
            ..Default::default()
        };
        test.change::<User>(anna, input).await;
        assert_eq!(archive.start_session(&before, HOUR).await.unwrap(), None);
        let now = test.actor(anna).await;
        assert!(archive.start_session(&now, HOUR).await.unwrap().is_some());
        let inactive = UserInput { is_active: Some(false), ..Default::default() };
        test.change::<User>(anna, inactive).await;
        assert_eq!(archive.start_session(&now, HOUR).await.unwrap(), None);
        assert_eq!(archive.start_session(&test.system, HOUR).await.unwrap(), None);
    }

    /// The change of the password ends all sessions. One that starts at the same
    /// moment must not stay.
    async fn a_new_password_ends_a_session_that_starts_at_the_same_time(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &[]).await;
        for _ in 0..5 {
            let actor = test.actor(anna).await;
            let input = UserInput {
                password: Some(NewPassword::new(random_password())),
                ..Default::default()
            };
            let starts = (0..8).map(|_| test.archive.start_session(&actor, HOUR));
            let starts = async {
                let mut sessions = Vec::new();
                for start in starts {
                    sessions.extend(start.await.unwrap());
                }
                sessions
            };
            let (sessions, _) = tokio::join!(starts, test.change::<User>(anna, input));
            for session in sessions {
                assert!(test.archive.by_session(&session).await.unwrap().is_none());
            }
        }
    }

    async fn a_new_password_has_the_new_form(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, first) = test.user("anna", &[]).await;
        let stored = test.password_hash(anna).await;
        assert!(stored.starts_with(NEW_FORM), "{stored}");
        assert!(is_right(&test, "anna", &first).await);
        assert_eq!(test.password_hash(anna).await, stored);

        let password = random_password();
        let input = UserInput {
            password: Some(NewPassword::new(password.clone())),
            ..Default::default()
        };
        test.change::<User>(anna, input).await;
        let changed = test.password_hash(anna).await;
        assert!(changed.starts_with(NEW_FORM) && changed != stored, "{changed}");
        assert!(is_right(&test, "anna", &password).await);
        assert!(!is_right(&test, "anna", &first).await);

        let administrator = |name: &str| NewAdministrator {
            username: name.into(),
            email: String::new(),
            password: Some(password.clone()),
        };
        test.archive.create_first_administrator(administrator("root")).await.unwrap();
        test.archive.create_administrator(administrator("second")).await.unwrap();
        for name in ["root", "second"] {
            let PasswordCheck::Right(actor) = check(&test, name, &password).await else {
                panic!("the administrator cannot sign in");
            };
            let stored = test.password_hash(actor.user_id().unwrap()).await;
            assert!(stored.starts_with(NEW_FORM), "{stored}");
        }
    }

    async fn an_old_password_gets_the_new_form_at_the_sign_in(test: TestDatabase) {
        let test = Test::new(test).await;
        let archive = &test.archive;
        let (anna, password) = test.user("anna", &["view_tag"]).await;
        let old = test.make_old(anna, &password).await;
        let token = archive.token_of(anna).await.unwrap();
        let session = start_session(&test, anna, 60).await;
        assert!(!is_right(&test, "anna", &password[1..]).await);
        assert_eq!(test.password_hash(anna).await, old);

        let PasswordCheck::Right(actor) = check(&test, "anna", &password).await else {
            panic!("the old password was refused");
        };
        let new = test.password_hash(anna).await;
        assert!(new.starts_with(NEW_FORM), "{new}");
        assert_eq!(actor.codes(), ["view_tag"]);
        assert!(archive.start_session(&actor, HOUR).await.unwrap().is_some());
        assert!(archive.by_session(&session).await.unwrap().is_some());
        assert!(archive.by_token(&token).await.unwrap().is_some());

        // The new form stays as it is.
        assert!(is_right(&test, "anna", &password).await);
        assert!(!is_right(&test, "anna", &password[1..]).await);
        assert_eq!(test.password_hash(anna).await, new);
    }

    /// The password is there only in the first step, so its form changes there.
    async fn the_new_form_changes_nothing_for_the_second_factor(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, password) = test.user("anna", &[]).await;
        let app = App::turn_on(&test, anna).await;
        let earlier = first_step(&test, "anna", &password).await;
        test.make_old(anna, &password).await;
        let key = first_step(&test, "anna", &password).await;
        assert!(test.password_hash(anna).await.starts_with(NEW_FORM));
        assert!(waits(&test, &earlier).await);
        let answer = second_step(&test, &key, &app.code(1)).await;
        assert!(matches!(answer, CodeCheck::Right(_)));
    }

    async fn an_inactive_user_keeps_the_old_form(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, password) = test.user("anna", &[]).await;
        let old = test.make_old(anna, &password).await;
        let active = |is_active| UserInput { is_active: Some(is_active), ..Default::default() };
        test.change::<User>(anna, active(false)).await;
        assert!(matches!(check(&test, "anna", &password).await, PasswordCheck::Inactive));
        assert_eq!(test.password_hash(anna).await, old);
        test.change::<User>(anna, active(true)).await;
        assert!(is_right(&test, "anna", &password).await);
    }

    /// Each of them has read the old form, and only one can store the new one.
    async fn sign_ins_at_the_same_moment_with_an_old_password_all_work(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, password) = test.user("anna", &[]).await;
        test.make_old(anna, &password).await;
        let sign_in = async || {
            let PasswordCheck::Right(actor) = check(&test, "anna", &password).await else {
                panic!("the password was refused");
            };
            let session = test.archive.start_session(&actor, HOUR).await.unwrap();
            session.expect("the password has changed")
        };
        let (one, two, three) = tokio::join!(sign_in(), sign_in(), sign_in());
        for session in [one, two, three] {
            assert!(test.archive.by_session(&session).await.unwrap().is_some());
        }
        assert!(test.password_hash(anna).await.starts_with(NEW_FORM));
    }

    /// PBKDF2 cannot tell a short password from the same one with this character
    /// at its end, and Argon2 can. Stored in the new form, it would lock the
    /// user out.
    async fn a_password_with_the_character_0_is_wrong(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &[]).await;
        let password = &random_password()[..20];
        let with_0 = format!("{password}\0");
        let old = test.make_old(anna, password).await;
        assert!(!is_right(&test, "anna", &with_0).await);
        assert_eq!(test.password_hash(anna).await, old);
        assert!(is_right(&test, "anna", password).await);
        assert!(!is_right(&test, "anna", &with_0).await);

        // So nobody can choose one.
        let input = UserInput {
            password: Some(NewPassword::new(with_0.clone())),
            ..Default::default()
        };
        let user = test.archive.open::<User>(&test.system, anna).await.unwrap();
        let refused = user.save(input, SharingInput::default(), Default::default()).await;
        let refused = refused.map(|_| ()).unwrap_err().to_string();
        assert!(refused.contains("The character 0"), "{refused}");
        let administrator = NewAdministrator {
            username: "root".into(),
            email: String::new(),
            password: Some(with_0),
        };
        test.archive.create_administrator(administrator).await.unwrap_err();
    }

    /// Another program can lock the accounts for long, such as a backup.
    async fn a_lock_on_the_accounts_holds_nobody_up(test: TestDatabase) {
        let test = Test::new(test).await;
        let mut users = Vec::new();
        for number in 0..12 {
            let name = format!("user{number}");
            let (id, password) = test.user(&name, &[]).await;
            let old = test.make_old(id, &password).await;
            users.push((id, name, password, old));
        }
        let (other, _) = test.user("other", &[]).await;
        let token = test.archive.token_of(other).await.unwrap();
        let lock = lock_accounts(&test).await;

        let start = Instant::now();
        let mut sign_ins = JoinSet::new();
        for (_, name, password, _) in &users {
            let (archive, name, password) = (test.archive.clone(), name.clone(), password.clone());
            sign_ins.spawn(async move { archive.check_password(&name, &password, None).await });
        }
        let mut longest = Duration::ZERO;
        while !sign_ins.is_empty() {
            let request = Instant::now();
            let actor = test.archive.by_token(&token).await.unwrap();
            assert_eq!(actor.unwrap().user_id(), Some(other));
            longest = longest.max(request.elapsed());
            while let Some(result) = sign_ins.try_join_next() {
                assert!(matches!(result.unwrap().unwrap(), PasswordCheck::Right(_)));
            }
            assert!(start.elapsed() < Duration::from_secs(20), "the sign-ins wait for the lock");
            sleep(Duration::from_millis(20)).await;
        }
        assert!(longest < Duration::from_secs(2), "a request with a token took {longest:?}");

        drop(lock);
        for (id, _, _, old) in &users {
            assert_eq!(test.password_hash(*id).await, *old);
        }
        let (id, name, password, _) = &users[0];
        assert!(is_right(&test, name, password).await);
        assert!(test.password_hash(*id).await.starts_with(NEW_FORM));
    }

    /// An import holds a lock on the user who gets the document until its end,
    /// and its server can hang.
    async fn a_sign_in_does_not_wait_for_a_new_document(test: TestDatabase) {
        let test = Test::new(test).await;
        let archive = &test.archive;
        // SQLite has one writer at a time. No other server can hang there.
        if test.database.system() == System::Sqlite {
            return;
        }
        let (anna, password) = test.user("anna", &[]).await;
        test.sql("UPDATE depaper_users SET email = 'anna@example.com'").await;
        let app = App::turn_on(&test, anna).await;
        let key = first_step(&test, "anna", &password).await;
        let actor = test.actor(anna).await;

        let document = NewDocument { owner: Some(anna), ..Default::default() };
        let mut import = test.database.begin().await.unwrap();
        document.write(&mut import).await;
        let sign_ins = async {
            assert!(archive.token_for(&actor).await.unwrap().is_some());
            assert!(archive.start_session(&actor, HOUR).await.unwrap().is_some());
            first_step(&test, "anna", &password).await;
            let session = second_step(&test, &key, &app.code(1)).await;
            assert!(matches!(session, CodeCheck::Right(_)));
            archive.new_password_links("anna@example.com").await.unwrap()
        };
        let links = timeout(Duration::from_secs(20), sign_ins).await;
        assert_eq!(links.expect("a sign-in waits for the import").len(), 1);
        import.commit().await.unwrap();
    }

    /// They share their lock on the account, so they do not take turns.
    async fn many_sign_ins_of_a_user_at_the_same_moment_all_work(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, password) = test.user("anna", &[]).await;
        test.sql("UPDATE depaper_users SET email = 'anna@example.com'").await;
        for _ in 0..5 {
            // Each new session removes the old ones first.
            for _ in 0..5 {
                start_session(&test, anna, 0).await;
            }
            test.sql("DELETE FROM depaper_api_tokens").await;
            let actor = test.actor(anna).await;
            let mut sign_ins = JoinSet::new();
            for number in 0..24 {
                let (archive, actor) = (test.archive.clone(), actor.clone());
                sign_ins.spawn(async move {
                    match number % 3 {
                        0 => archive.token_for(&actor).await.map(|token| token.is_some()),
                        1 => archive.start_session(&actor, HOUR).await.map(|key| key.is_some()),
                        _ => {
                            let links = archive.new_password_links("anna@example.com").await;
                            links.map(|links| links.len() == 1)
                        }
                    }
                });
            }
            while let Some(result) = sign_ins.join_next().await {
                assert!(result.unwrap().unwrap());
            }
        }

        // One of the second steps uses the code, and no other can use it again.
        // The app has another code when 30 seconds are over.
        let code = App::turn_on(&test, anna).await.code(1);
        let mut steps = JoinSet::new();
        for _ in 0..8 {
            let key = first_step(&test, "anna", &password).await;
            let (archive, code) = (test.archive.clone(), code.clone());
            steps.spawn(async move { archive.finish_second_step(&key, &code, HOUR).await });
        }
        let mut right = 0;
        while let Some(result) = steps.join_next().await {
            match result.unwrap().unwrap() {
                CodeCheck::Right(_) => right += 1,
                CodeCheck::Wrong => {}
                CodeCheck::Over => panic!("the sign-in has ended"),
            }
        }
        assert_eq!(right, 1);
    }

    async fn a_code_of_the_app_works_once(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, password) = test.user("anna", &[]).await;
        let app = App::turn_on(&test, anna).await;
        let use_code = async |password: &str, code: &str| {
            match check(&test, "anna", password).await {
                PasswordCheck::Right(_) => panic!("the code was not needed"),
                PasswordCheck::Wrong
                | PasswordCheck::Inactive
                | PasswordCheck::Unconfirmed(_) => false,
                PasswordCheck::NeedsCode(user) => {
                    test.archive.check_code(user, code).await.unwrap().is_some()
                }
            }
        };
        for wrong in ["", "000", "abcdef", &app.code(-9), &app.code(9)] {
            assert!(!use_code(&password, wrong).await, "{wrong}");
        }
        // The next code instead of the current one, because the clock can go on
        // between two lines.
        let code = app.code(1);
        assert!(!use_code("wrong", &code).await);
        let (one, other) = tokio::join!(use_code(&password, &code), use_code(&password, &code));
        assert!(one != other, "{one} {other}");
        assert!(!use_code(&password, &code).await);
        // Nobody can go back to an older code.
        assert!(!use_code(&password, &app.code(0)).await);
    }

    async fn a_session_starts_after_the_code(test: TestDatabase) {
        let test = Test::new(test).await;
        let archive = &test.archive;
        let (anna, password) = test.user("anna", &[]).await;
        let app = App::turn_on(&test, anna).await;
        let key = first_step(&test, "ANNA", &password).await;
        assert_eq!(archive.second_step(&key).await.unwrap().as_deref(), Some("anna"));
        // The key opens nothing.
        assert!(archive.by_session(&key).await.unwrap().is_none());
        for wrong in ["", "000", &app.code(9)] {
            assert!(matches!(second_step(&test, &key, wrong).await, CodeCheck::Wrong), "{wrong}");
        }
        let altered = format!("{}x", &key[1..]);
        for other in ["", &altered, &key.to_uppercase()] {
            assert!(!waits(&test, other).await);
            assert!(matches!(second_step(&test, other, &app.code(1)).await, CodeCheck::Over));
        }
        let CodeCheck::Right(session) = second_step(&test, &key, &app.code(1)).await else {
            panic!("the code was refused");
        };
        assert!(session != key);
        let actor = archive.by_session(&session).await.unwrap().unwrap();
        assert_eq!(actor.user_id(), Some(anna));
        // Neither the session nor the key is good for another step.
        for old in [&key, &session] {
            assert!(!waits(&test, old).await);
            assert!(matches!(second_step(&test, old, &app.code(1)).await, CodeCheck::Over));
        }
    }

    async fn the_second_step_ends_with_everything_that_ends_a_session(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, mut password) = test.user("anna", &[]).await;
        let app = App::turn_on(&test, anna).await;

        let canceled = first_step(&test, "anna", &password).await;
        let other = first_step(&test, "anna", &password).await;
        test.archive.end_second_step(&canceled).await.unwrap();
        assert!(!waits(&test, &canceled).await && waits(&test, &other).await);

        let new = random_password();
        let input = UserInput {
            password: Some(NewPassword::new(new.clone())),
            ..Default::default()
        };
        test.change::<User>(anna, input).await;
        assert!(!waits(&test, &other).await);
        assert!(matches!(second_step(&test, &other, &app.code(1)).await, CodeCheck::Over));

        password = new;
        let key = first_step(&test, "anna", &password).await;
        let active = |is_active| UserInput { is_active: Some(is_active), ..Default::default() };
        test.change::<User>(anna, active(false)).await;
        assert!(matches!(second_step(&test, &key, &app.code(1)).await, CodeCheck::Over));
        test.change::<User>(anna, active(true)).await;
        assert!(matches!(second_step(&test, &key, &app.code(1)).await, CodeCheck::Over));

        let key = first_step(&test, "anna", &password).await;
        test.sql("UPDATE depaper_sessions SET expires_at = 1").await;
        assert!(!waits(&test, &key).await);
        assert!(matches!(second_step(&test, &key, &app.code(1)).await, CodeCheck::Over));
        assert_eq!(test.archive.remove_expired_sessions().await.unwrap(), 1);

        // Another key of the installation, as for sessions.
        let key = first_step(&test, "anna", &password).await;
        let archive = Archive::new(test.database.clone()).with_secret_key(&random_password());
        assert!(archive.second_step(&key).await.unwrap().is_none());

        // Somebody has turned the app off. Now the password alone is enough, but
        // this step does not know whether it is still the right one to ask.
        test.sql("DELETE FROM depaper_second_factors").await;
        assert!(!waits(&test, &key).await);
        assert!(matches!(second_step(&test, &key, &app.code(1)).await, CodeCheck::Over));
    }

    async fn a_recovery_code_works_once(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, password) = test.user("anna", &[]).await;
        let app = App::turn_on(&test, anna).await;
        // The second one was used in the old installation.
        let codes = RecoveryCodes::add(&test, anna, 0b10).await;
        let use_code = async |code: &str| {
            let key = first_step(&test, "anna", &password).await;
            matches!(second_step(&test, &key, code).await, CodeCheck::Right(_))
        };
        assert!(!use_code(&codes.code(1)).await);
        assert!(!use_code(&codes.code(10)).await, "there are only ten");
        let one = codes.code(0);
        let (one, other) = tokio::join!(use_code(&one), use_code(&one));
        assert!(one != other, "{one} {other}");
        // Two different codes at the same moment are both right.
        let (one, other) = (codes.code(2), codes.code(3));
        let (one, other) = tokio::join!(use_code(&one), use_code(&other));
        assert!(one && other);
        // People type a code as they see it.
        let last = codes.code(9);
        assert!(use_code(&format!(" {} {}\t", &last[..4], &last[4..])).await);
        for used in [0, 1, 2, 3, 9] {
            assert!(!use_code(&codes.code(used)).await, "{used}");
        }
        assert!(use_code(&app.code(1)).await);

        // The rest of the stored value stays as it was.
        let mut connection = test.database.connection().await.unwrap();
        let stored = Query::select()
            .column(Alias::new("secret"))
            .from(Alias::new("depaper_second_factors"))
            .and_where(Expr::col(Alias::new("kind")).eq("recovery_codes"))
            .take();
        let (stored,): (String,) = connection.fetch_one(&stored).await.unwrap();
        let stored: serde_json::Value = serde_json::from_str(&stored).unwrap();
        assert_eq!(stored["used_mask"], 0b10_0000_1111);
        assert_eq!(stored["viewed_at"], 1_766_470_000.25);
    }

    /// The API takes only the app, see #24.
    async fn a_recovery_code_is_for_the_page_alone(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, password) = test.user("anna", &[]).await;
        App::turn_on(&test, anna).await;
        let codes = RecoveryCodes::add(&test, anna, 0).await;
        let PasswordCheck::NeedsCode(user) = check(&test, "anna", &password).await else {
            panic!("the code is not needed");
        };
        assert!(test.archive.check_code(user, &codes.code(0)).await.unwrap().is_none());
    }

    async fn the_first_administrator_changes_no_account(test: TestDatabase) {
        let test = Test::new(test).await;
        let (_, old) = test.user("anna", &[]).await;
        let password = random_password();
        let create = async |name: &str| {
            let new = NewAdministrator {
                username: name.into(),
                email: "root@localhost".into(),
                // The rules for passwords do not count here.
                password: Some(password[..3].into()),
            };
            test.archive.create_first_administrator(new).await.unwrap()
        };
        assert_eq!(create("anna").await, FirstAdministrator::NameExists);
        assert!(is_right(&test, "anna", &old).await);
        let (one, other) = tokio::join!(create("root"), create("root"));
        assert!(one != other && [one, other].contains(&FirstAdministrator::Created));
        assert_eq!(create("second").await, FirstAdministrator::SuperuserExists);
        let PasswordCheck::Right(root) = check(&test, "root", &password[..3]).await else {
            panic!("the administrator cannot sign in");
        };
        assert!(root.is_superuser() && root.is_staff());
        assert_eq!(root.codes().len(), 178);
    }
}

/// Lets nobody change an account until the end of the transaction.
async fn lock_accounts(test: &Test) -> Transaction {
    let system = test.database.system();
    if system == System::Postgres {
        test.sql(
            "CREATE FUNCTION lock_accounts() RETURNS BIGINT LANGUAGE plpgsql AS \
             'BEGIN LOCK TABLE depaper_users IN SHARE MODE; RETURN 1; END'",
        )
        .await;
    }
    let mut transaction = test.database.begin().await.unwrap();
    match system {
        // The transaction has the lock from its beginning.
        System::Sqlite => {}
        System::Postgres => {
            let lock = Query::select().expr(Expr::cust("lock_accounts()")).take();
            transaction.fetch_one::<(i64,)>(&lock).await.unwrap();
        }
        System::MariaDb => {
            let update = Query::update()
                .table(Alias::new("depaper_users"))
                .value(Alias::new("first_name"), "locked")
                .take();
            transaction.execute(&update).await.unwrap();
        }
    }
    transaction
}

/// Changes the account of a user with an old password while the sign-in is
/// between its check and the new form.
async fn sign_in_during(change: (&str, Expr)) -> (Test, i64, String) {
    let test = Test::new(TestDatabase::create(System::Postgres).await).await;
    let (anna, password) = test.user("anna", &[]).await;
    let old = test.make_old(anna, &password).await;
    let mut transaction = test.database.begin().await.unwrap();
    let (column, value) = change;
    let update = Query::update()
        .table(Alias::new("depaper_users"))
        .value(Alias::new(column), value)
        .and_where(Expr::col(Alias::new("id")).eq(anna))
        .take();
    transaction.execute(&update).await.unwrap();
    let commit = async {
        test.wait_for_locks(1).await;
        transaction.commit().await.unwrap();
    };
    let (result, ()) = tokio::join!(check(&test, "anna", &password), commit);
    assert!(matches!(result, PasswordCheck::Wrong));
    (test, anna, old)
}

#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn a_password_that_changes_during_the_sign_in_wins_on_postgres() {
    let new = old_hash(&random_password());
    let (test, anna, _) = sign_in_during(("password_hash", new.as_str().into())).await;
    assert_eq!(test.password_hash(anna).await, new);
}

#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn a_user_who_is_deactivated_in_between_stays_out_on_postgres() {
    let (test, anna, old) = sign_in_during(("is_active", false.into())).await;
    assert_eq!(test.password_hash(anna).await, old);
    let user = test.archive.get::<User>(&test.system, anna, false).await;
    assert!(!user.unwrap().object.is_active);
}

/// Such as on a full disk. Reading documents works there.
#[tokio::test]
async fn a_database_that_cannot_store_the_new_form_refuses_nobody() {
    let test = Test::new(TestDatabase::create(System::Sqlite).await).await;
    let (anna, password) = test.user("anna", &[]).await;
    let old = test.make_old(anna, &password).await;
    test.sql(
        "CREATE TRIGGER full BEFORE UPDATE ON depaper_users
         BEGIN SELECT RAISE(FAIL, 'no space'); END",
    )
    .await;
    let log = Log::start();
    assert!(is_right(&test, "anna", &password).await);
    assert_eq!(test.password_hash(anna).await, old);
    let lines = log.lines("in the new form");
    let [line] = &lines[..] else {
        panic!("{lines:?}")
    };
    assert!(
        line.contains("no space") && !line.contains("sha256"),
        "{line}"
    );
}

/// Such a text can come from a damaged database, or from somebody who wants to
/// stop the server.
#[tokio::test]
async fn the_log_names_a_user_whose_password_cannot_be_checked() {
    let test = Test::new(TestDatabase::create(System::Sqlite).await).await;
    let (anna, password) = test.user("anna", &[]).await;
    let log = Log::start();
    let rounds = "pbkdf2_sha256$10000001$";
    let absurd = old_hash(&password).replace("pbkdf2_sha256$1000$", rounds);
    let twice = test.password_hash(anna).await.replace("$m=", "$m=8,m=");
    for text in [absurd.as_str(), &twice, "md5$secret"] {
        let update = format!("UPDATE depaper_users SET password_hash = '{text}' WHERE id = {anna}");
        test.sql(&update).await;
        assert!(!is_right(&test, "anna", &password).await, "{text}");
        assert_eq!(test.password_hash(anna).await, text);
    }
    let lines = log.lines(&format!("the stored password of user {anna}"));
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(lines.iter().all(|line| !line.contains('$')), "{lines:?}");
}

/// Changes an account while every kind of sign-in begins. They wait until the
/// change is there, and then the account may not sign in like this anymore.
async fn sign_ins_wait_for_a_change(system: System) {
    for is_new_password in [true, false] {
        let test = Test::new(TestDatabase::create(system).await).await;
        let (anna, password) = test.user("anna", &[]).await;
        test.sql("UPDATE depaper_users SET email = 'anna@example.com'")
            .await;
        let code = App::turn_on(&test, anna).await.code(1);
        let key = first_step(&test, "anna", &password).await;
        let actor = test.actor(anna).await;

        let (column, value) = match is_new_password {
            true => ("password_hash", Expr::from("another")),
            false => ("is_active", false.into()),
        };
        let mut change = test.database.begin().await.unwrap();
        let update = Query::update()
            .table(Alias::new("depaper_users"))
            .value(Alias::new(column), value)
            .and_where(Expr::col(Alias::new("id")).eq(anna))
            .take();
        change.execute(&update).await.unwrap();
        if is_new_password {
            let sessions = Query::delete()
                .from_table(Alias::new("depaper_sessions"))
                .take();
            assert_eq!(change.execute(&sessions).await.unwrap(), 1);
        }
        let commit = async {
            test.wait_for_locks(4).await;
            change.commit().await.unwrap();
        };
        let (token, session, step, links, ()) = tokio::join!(
            test.archive.token_for(&actor),
            test.archive.start_session(&actor, HOUR),
            second_step(&test, &key, &code),
            test.archive.new_password_links("anna@example.com"),
            commit
        );
        assert_eq!(token.unwrap(), None, "{column}");
        assert_eq!(session.unwrap(), None, "{column}");
        assert!(matches!(step, CodeCheck::Over), "{column}");
        // Whoever has the mail address may ask for a link at any time.
        assert_eq!(links.unwrap().len(), usize::from(is_new_password));
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn sign_ins_wait_for_a_change_with_postgres() {
    sign_ins_wait_for_a_change(System::Postgres).await;
}

#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn sign_ins_wait_for_a_change_with_mariadb() {
    sign_ins_wait_for_a_change(System::MariaDb).await;
}

/// Two sign-ins of one user have both ended their waiting row, and now each one
/// needs what the other one has. MariaDB stops one of them, and it runs again.
async fn two_second_steps_at_the_same_point(system: System) {
    let test = Test::new(TestDatabase::create(system).await).await;
    let (anna, password) = test.user("anna", &[]).await;
    App::turn_on(&test, anna).await;
    let codes = RecoveryCodes::add(&test, anna, 0).await;
    let one = first_step(&test, "anna", &password).await;
    let other = first_step(&test, "anna", &password).await;
    let row = Query::select()
        .column(Alias::new("secret"))
        .from(Alias::new("depaper_second_factors"))
        .and_where(Expr::col(Alias::new("kind")).eq("recovery_codes"))
        .lock(LockType::Update)
        .take();
    let mut transaction = test.database.begin().await.unwrap();
    let _: (String,) = transaction.fetch_one(&row).await.unwrap();
    let commit = async {
        test.wait_for_locks(2).await;
        transaction.commit().await.unwrap();
    };
    let (first, second) = (codes.code(0), codes.code(1));
    let (one, other, ()) = tokio::join!(
        second_step(&test, &one, &first),
        second_step(&test, &other, &second),
        commit
    );
    assert!(matches!(one, CodeCheck::Right(_)));
    assert!(matches!(other, CodeCheck::Right(_)));
}

#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn two_second_steps_both_work_with_postgres() {
    two_second_steps_at_the_same_point(System::Postgres).await;
}

#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn two_second_steps_both_work_with_mariadb() {
    two_second_steps_at_the_same_point(System::MariaDb).await;
}

/// Somebody has used a recovery code, and this is not committed yet. A second
/// sign-in with the same code waits and gets nothing.
async fn a_recovery_code_waits_for_its_first_use(system: System) {
    let test = Test::new(TestDatabase::create(system).await).await;
    let (anna, password) = test.user("anna", &[]).await;
    App::turn_on(&test, anna).await;
    let codes = RecoveryCodes::add(&test, anna, 0).await;
    let key = first_step(&test, "anna", &password).await;
    let mut first = test.database.begin().await.unwrap();
    let update = Query::update()
        .table(Alias::new("depaper_second_factors"))
        .value(Alias::new("secret"), codes.stored(1))
        .and_where(Expr::col(Alias::new("kind")).eq("recovery_codes"))
        .take();
    assert_eq!(first.execute(&update).await.unwrap(), 1);
    let commit = async {
        test.wait_for_locks(1).await;
        first.commit().await.unwrap();
    };
    let code = codes.code(0);
    let (second, ()) = tokio::join!(second_step(&test, &key, &code), commit);
    assert!(matches!(second, CodeCheck::Wrong));
    let other = second_step(&test, &key, &codes.code(1)).await;
    assert!(matches!(other, CodeCheck::Right(_)));
}

#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn a_recovery_code_waits_for_its_first_use_with_postgres() {
    a_recovery_code_waits_for_its_first_use(System::Postgres).await;
}

#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn a_recovery_code_waits_for_its_first_use_with_mariadb() {
    a_recovery_code_waits_for_its_first_use(System::MariaDb).await;
}
