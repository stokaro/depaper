//! Turning the authenticator app on and off, on every supported system.

mod common;

use common::app::App;
use common::{Test, TestDatabase, random_password};
use depaper_core::{Actor, Error, PasswordCheck, User, UserInput};
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};

/// The fields of a refused request.
fn fields<T>(result: Result<T, Error>) -> Vec<&'static str> {
    match result {
        Err(Error::Invalid(problems)) => problems.into_iter().map(|one| one.field).collect(),
        Err(error) => panic!("{error}"),
        Ok(_) => panic!("the request was not refused"),
    }
}

async fn needs_code(test: &Test, name: &str, password: &str) -> bool {
    let check = test.archive.check_password(name, password, None);
    match check.await.unwrap() {
        PasswordCheck::Right(_) => false,
        PasswordCheck::NeedsCode(_) => true,
        _ => panic!("the password of {name} is wrong"),
    }
}

/// The rows about second factors.
async fn stored(test: &Test) -> i64 {
    let count = Query::select()
        .expr(Expr::col(Alias::new("user_id")).count())
        .from(Alias::new("depaper_second_factors"))
        .take();
    let mut connection = test.database.connection().await.unwrap();
    let (count,) = connection.fetch_one(&count).await.unwrap();
    count
}

async fn is_right(test: &Test, name: &str, password: &str, code: &str) -> bool {
    let check = test.archive.check_password(name, password, None);
    let PasswordCheck::NeedsCode(user) = check.await.unwrap() else {
        panic!("{name} needs no code");
    };
    test.archive.check_code(user, code).await.unwrap().is_some()
}

on_every_system! {
    async fn an_app_is_turned_on_with_its_code(test: TestDatabase) {
        let test = Test::new(test).await;
        let (id, password) = test.user("anna", &[]).await;
        let anna = test.actor(id).await;
        let archive = &test.archive;
        let [secret, other] = [(); 2].map(|()| archive.new_app_secret().unwrap());
        assert_ne!(secret, other);
        assert_eq!(secret.len(), 32);
        let app = App::with_secret(&secret);
        let on = async |secret: &str, code: &str| {
            archive.turn_on_second_factor(&anna, secret, code).await
        };

        // A code of another secret, and one that is long over.
        for wrong in [App::with_secret(&other).code(0), app.code(-2), app.code(-9), String::new()] {
            assert!(on(&secret, &wrong).await.unwrap().is_none());
        }
        assert!(!needs_code(&test, "anna", &password).await);
        let long = "A".repeat(200);
        for wrong in ["", "ABC", "ABCDEFGHABCDEFG1", &secret[..12], &long] {
            assert_eq!(fields(on(wrong, "123456").await), ["secret"], "{wrong}");
        }

        let code = app.code(0);
        let typed = format!("{} {}", &code[..3], &code[3..]);
        let codes = on(&secret, &typed).await.unwrap().unwrap();
        let is_code = |code: &String| {
            code.len() == 8 && code.bytes().all(|digit| digit.is_ascii_digit())
        };
        assert!(codes.iter().all(is_code), "one is no code");
        assert_eq!(codes.len(), 10);
        assert!(needs_code(&test, "anna", &password).await);
        // The code is used now.
        assert!(!is_right(&test, "anna", &password, &code).await);
        assert!(is_right(&test, "anna", &password, &app.code(1)).await);

        let new = App::with_secret(&other).code(0);
        assert_eq!(fields(on(&other, &new).await), ["non_field_errors"]);
        assert!(archive.turn_on_second_factor(&test.system, &secret, &app.code(0)).await.is_err());
    }

    async fn turning_off_removes_everything(test: TestDatabase) {
        let test = Test::new(test).await;
        let archive = &test.archive;
        let (anna, password) = test.user("anna", &["change_user", "view_user"]).await;
        let (bert, _) = test.user("bert", &["change_user", "view_user"]).await;
        let (root, _) = test.user("root", &[]).await;
        let superuser = UserInput { is_superuser: Some(true), ..Default::default() };
        test.change::<User>(root, superuser).await;
        let [anna_actor, bert_actor, root_actor] =
            [test.actor(anna).await, test.actor(bert).await, test.actor(root).await];
        let turn_on = async || {
            let secret = archive.new_app_secret().unwrap();
            let code = App::with_secret(&secret).code(0);
            let codes = archive.turn_on_second_factor(&anna_actor, &secret, &code).await;
            codes.unwrap().unwrap()
        };
        let off = async |actor: &Actor, user: i64| match archive
            .turn_off_second_factor_of(actor, user)
            .await
        {
            Ok(()) => 200,
            Err(Error::NotFound) => 404,
            Err(Error::Forbidden(_)) => 403,
            Err(error) => panic!("{error}"),
        };
        let missing = archive.turn_off_second_factor(&anna_actor).await;
        assert!(matches!(missing, Err(Error::NotFound)));

        let old = turn_on().await;
        assert_eq!(off(&bert_actor, anna).await, 403);
        assert_eq!(off(&bert_actor, 4711).await, 403);
        // The profile is the place for the own account.
        assert_eq!(off(&anna_actor, anna).await, 403);
        assert!(needs_code(&test, "anna", &password).await);
        archive.turn_off_second_factor(&anna_actor).await.unwrap();
        assert!(!needs_code(&test, "anna", &password).await);
        assert_eq!(off(&root_actor, anna).await, 404);
        assert_eq!(off(&root_actor, 4711).await, 404);

        // The recovery codes on the old paper are gone.
        let new = turn_on().await;
        assert!(new.iter().all(|code| !old.contains(code)));
        assert_eq!(off(&root_actor, anna).await, 200);
        let user = archive.get::<User>(&root_actor, anna, false).await.unwrap();
        assert!(!user.object.has_second_factor);
        assert_eq!(stored(&test).await, 0);
    }

    async fn two_apps_at_the_same_moment_are_one(test: TestDatabase) {
        let test = Test::new(test).await;
        let archive = &test.archive;
        for round in 0..5 {
            let name = format!("user{round}");
            let (id, password) = test.user(&name, &[]).await;
            let actor = test.actor(id).await;
            let [one, other] = [(); 2].map(|()| archive.new_app_secret().unwrap());
            let turn_on = async |secret: &str| {
                let code = App::with_secret(secret).code(0);
                archive.turn_on_second_factor(&actor, secret, &code).await
            };
            let results = <[_; 2]>::from(tokio::join!(turn_on(&one), turn_on(&other)));
            let is_on = results.map(|result| match result {
                Ok(codes) => codes.is_some(),
                Err(Error::Invalid(_)) => false,
                Err(error) => panic!("{error}"),
            });
            assert!(is_on[0] ^ is_on[1], "{is_on:?}");
            let winner = if is_on[0] { &one } else { &other };
            let code = App::with_secret(winner).code(1);
            assert!(is_right(&test, &name, &password, &code).await);
        }
        assert_eq!(stored(&test).await, 10);
        let wrong = test.archive.check_password("user0", &random_password(), None).await;
        assert!(matches!(wrong.unwrap(), PasswordCheck::Wrong));
    }
}
