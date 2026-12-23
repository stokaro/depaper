//! From a password, a token or a session to an actor, on every supported
//! system.

mod common;

use std::time::Duration;

use common::app::App;
use common::{Test, TestDatabase, random_password};
use depaper_core::{
    Actor, Archive, FirstAdministrator, NewAdministrator, NewPassword, PasswordCheck, User,
    UserInput,
};

async fn check(test: &Test, name: &str, password: &str) -> PasswordCheck {
    let check = test.archive.check_password(name, password, None);
    check.await.unwrap()
}

async fn is_right(test: &Test, name: &str, password: &str) -> bool {
    matches!(check(test, name, password).await, PasswordCheck::Right(_))
}

const HOUR: Duration = Duration::from_secs(60 * 60);

async fn start_session(test: &Test, user: i64, seconds: u64) -> String {
    let actor = test.actor(user).await;
    let session = test
        .archive
        .start_session(&actor, Duration::from_secs(seconds));
    session.await.unwrap().unwrap()
}

on_every_system! {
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
        let superuser = UserInput { is_superuser: Some(true), ..Default::default() };
        test.change::<User>(anna, superuser).await;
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

    async fn a_code_of_the_app_works_once(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, password) = test.user("anna", &[]).await;
        let app = App::turn_on(&test, anna).await;
        let use_code = async |password: &str, code: &str| {
            match check(&test, "anna", password).await {
                PasswordCheck::Right(_) => panic!("the code was not needed"),
                PasswordCheck::Wrong | PasswordCheck::Inactive => false,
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
