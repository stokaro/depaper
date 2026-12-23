//! From a password, a token or a session to an actor, on every supported
//! system.

mod common;

use std::time::Duration;

use common::app::App;
use common::{Test, TestDatabase, random_password};
use depaper_core::{
    Actor, FirstAdministrator, NewAdministrator, NewPassword, PasswordCheck, User, UserInput,
};

async fn check(test: &Test, name: &str, password: &str) -> PasswordCheck {
    let check = test.archive.check_password(name, password, None);
    check.await.unwrap()
}

async fn is_right(test: &Test, name: &str, password: &str) -> bool {
    matches!(check(test, name, password).await, PasswordCheck::Right(_))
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
        let session = archive.start_session(anna, Duration::from_secs(60)).await.unwrap();
        assert!(archive.by_token(&token).await.unwrap().is_some());
        assert!(archive.by_session(&session).await.unwrap().is_some());

        let active = |is_active| UserInput { is_active: Some(is_active), ..Default::default() };
        test.change::<User>(anna, active(false)).await;
        assert!(!is_right(&test, "anna", &password).await);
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
        let start = async |seconds| {
            archive.start_session(anna, Duration::from_secs(seconds)).await.unwrap()
        };
        let is_open = async |key: &str| archive.by_session(key).await.unwrap().is_some();
        let (one, other, old) = (start(60).await, start(60).await, start(0).await);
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

    async fn a_code_of_the_app_works_once(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, password) = test.user("anna", &[]).await;
        let app = App::turn_on(&test, anna).await;
        let use_code = async |password: &str, code: &str| {
            match check(&test, "anna", password).await {
                PasswordCheck::Right(_) => panic!("the code was not needed"),
                PasswordCheck::Wrong => false,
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
        assert_eq!(root.codes().len(), 174);
    }
}
