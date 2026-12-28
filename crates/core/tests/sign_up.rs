//! What somebody can do about an account before the sign-in, on every
//! supported system: sign up, confirm a mail address and get a new password.

mod common;

use std::time::Duration;

use common::app::App;
use common::{NewDocument, Test, TestDatabase, random_password};
use depaper_core::{
    Actor, Archive, Confirmation, Error, NewAccount, NewPassword, NewPasswordLink, PasswordCheck,
    ProfileInput, SignUp, SignUpRules, User, UserInput,
};
use depaper_database::System;
use depaper_database::sea_query::{Alias, Expr, LockType, Query};
use tokio::task::JoinSet;

const CLOSED: SignUpRules<'_> = SignUpRules {
    is_open: false,
    groups: &[],
};

const OPEN: SignUpRules<'_> = SignUpRules {
    is_open: true,
    groups: &[],
};

const HOUR: Duration = Duration::from_secs(60 * 60);

fn new(name: &str, email: &str) -> SignUp {
    SignUp {
        username: name.into(),
        email: email.into(),
        password: random_password(),
    }
}

/// The account of a visitor who may sign up.
async fn visitor(test: &Test, name: &str, email: &str) -> NewAccount {
    let account = test.archive.sign_up(new(name, email), OPEN).await;
    account.unwrap().unwrap()
}

async fn user(test: &Test, id: i64) -> User {
    let user = test.archive.get::<User>(&Actor::system(), id, false).await;
    user.unwrap().object
}

async fn users(test: &Test) -> i64 {
    let count = Query::select()
        .expr(Expr::cust("COUNT(*)"))
        .from(Alias::new("depaper_users"))
        .take();
    let mut connection = test.database.connection().await.unwrap();
    let (count,) = connection.fetch_one(&count).await.unwrap();
    count
}

fn fields(result: Result<Option<NewAccount>, Error>) -> Vec<&'static str> {
    match result {
        Err(Error::Invalid(problems)) => problems.into_iter().map(|one| one.field).collect(),
        Err(error) => panic!("{error}"),
        Ok(_) => panic!("the account was created"),
    }
}

/// A user of the administrator with this address.
async fn with_address(test: &Test, name: &str, email: &str) -> i64 {
    let (id, _) = test.user(name, &[]).await;
    let input = UserInput {
        email: Some(email.into()),
        ..Default::default()
    };
    test.change::<User>(id, input).await;
    id
}

async fn links(test: &Test, address: &str) -> Vec<NewPasswordLink> {
    test.archive.new_password_links(address).await.unwrap()
}

async fn link(test: &Test, address: &str) -> String {
    let [link] = <[_; 1]>::try_from(links(test, address).await).ok().unwrap();
    link.key
}

async fn works(test: &Test, link: &str) -> bool {
    let account = test.archive.account_of_link(link).await.unwrap();
    account.is_some()
}

async fn check(archive: &Archive, name: &str, password: &str) -> PasswordCheck {
    archive.check_password(name, password, None).await.unwrap()
}

on_every_system! {
    async fn the_first_account_can_do_everything(database: TestDatabase) {
        let test = Test::new(database).await;
        assert!(test.archive.is_new().await.unwrap());
        // An old installation had accounts for itself.
        for name in ["consumer", "AnonymousUser"] {
            let (id, _) = test.user(name, &[]).await;
            assert!(!test.archive.is_new().await.unwrap());
            test.sql(&format!("UPDATE depaper_users SET is_internal = TRUE WHERE id = {id}")).await;
        }
        assert!(test.archive.is_new().await.unwrap());

        let account = test.archive.sign_up(new("root", "root@example.org"), CLOSED).await;
        let account = account.unwrap().unwrap();
        assert!(account.is_first);
        let root = user(&test, account.actor.user_id().unwrap()).await;
        assert!(root.is_superuser && root.is_staff && root.is_active);
        assert_eq!((&*root.username, &*root.email), ("root", "root@example.org"));

        let second = test.archive.sign_up(new("eve", ""), CLOSED).await;
        assert!(second.unwrap().is_none());
        // Not even the rules for passwords say something then.
        let weak = SignUp { password: "short".into(), ..new("eve", "") };
        assert!(test.archive.sign_up(weak, CLOSED).await.unwrap().is_none());
        // With the two of the old installation.
        assert_eq!(users(&test).await, 3);
    }

    async fn an_archive_with_a_document_is_not_new(database: TestDatabase) {
        let test = Test::new(database).await;
        let document = NewDocument::titled("A").insert(&test.database).await;
        assert!(test.archive.sign_up(new("eve", ""), CLOSED).await.unwrap().is_none());
        test.sql(&format!("UPDATE depaper_documents SET deleted_at = 1 WHERE id = {document}")).await;
        assert!(!test.archive.is_new().await.unwrap());
        assert!(test.archive.sign_up(new("eve", ""), CLOSED).await.unwrap().is_none());
        assert_eq!(users(&test).await, 0);

        // While everybody can sign up, the first one is like the others.
        let account = visitor(&test, "anna", "").await;
        assert!(!account.is_first);
        let anna = user(&test, account.actor.user_id().unwrap()).await;
        assert!(!anna.is_superuser && !anna.is_staff && anna.inherited_permissions.is_empty());
    }

    async fn of_many_first_visitors_one_can_do_everything(database: TestDatabase) {
        let test = Test::new(database).await;
        for is_open in [false, true] {
            let mut visitors = JoinSet::new();
            for number in 0..6 {
                let archive = test.archive.clone();
                visitors.spawn(async move {
                    let rules = SignUpRules { is_open, groups: &[] };
                    archive.sign_up(new(&format!("visitor{number}"), ""), rules).await
                });
            }
            let accounts = visitors.join_all().await;
            let accounts: Vec<_> = accounts.into_iter().filter_map(Result::unwrap).collect();
            assert_eq!(accounts.len(), if is_open { 6 } else { 1 });
            let mut superusers = 0;
            for account in &accounts {
                let user = user(&test, account.actor.user_id().unwrap()).await;
                assert_eq!(user.is_superuser, account.is_first);
                superusers += usize::from(user.is_superuser);
            }
            assert_eq!(superusers, 1);
            test.sql("DELETE FROM depaper_users").await;
        }
    }

    async fn a_new_account_joins_the_groups_that_exist(database: TestDatabase) {
        let test = Test::new(database).await;
        test.user("root", &[]).await;
        let group = test.group("new", &["view_document"]).await;
        test.group("other", &["delete_document"]).await;
        let groups = ["new".into(), "missing".into()];
        let rules = SignUpRules { groups: &groups, ..OPEN };
        let account = test.archive.sign_up(new("anna", ""), rules).await.unwrap().unwrap();
        assert_eq!(account.missing_groups, ["missing"]);
        let anna = user(&test, account.actor.user_id().unwrap()).await;
        assert_eq!(anna.groups, [group]);
        assert!(anna.permissions.is_empty() && !anna.is_superuser && !anna.is_staff);
    }

    async fn a_name_and_an_address_belong_to_one_account(database: TestDatabase) {
        let test = Test::new(database).await;
        with_address(&test, "Anna", "Anna@Example.org").await;
        visitor(&test, "bob", "bob@example.org").await;
        for (name, email, expected) in [
            ("Anna", "", vec!["username"]),
            ("aNNA", "", vec!["username"]),
            ("carl", "anna@example.org", vec!["email"]),
            ("carl", "BOB@example.org", vec!["email"]),
            ("BOB", "anna@example.ORG", vec!["username", "email"]),
        ] {
            let result = test.archive.sign_up(new(name, email), OPEN).await;
            assert_eq!(fields(result), expected, "{name} {email}");
        }
        assert_eq!(users(&test).await, 2);

        // Two visitors want the same name at the same moment.
        let mut visitors = JoinSet::new();
        for name in ["dora", "Dora", "DORA"] {
            let archive = test.archive.clone();
            visitors.spawn(async move { archive.sign_up(new(name, ""), OPEN).await });
        }
        let results = visitors.join_all().await;
        assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
        assert_eq!(users(&test).await, 3);
    }

    async fn a_weak_password_creates_no_account(database: TestDatabase) {
        let test = Test::new(database).await;
        for password in ["short", "12345678", "password", "anna.smith", "a\0bcdefghijk"] {
            let weak = SignUp {
                password: password.into(),
                ..new("anna", "anna.smith@example.org")
            };
            assert_eq!(fields(test.archive.sign_up(weak, CLOSED).await), ["password"]);
        }
        let wrong_name = test.archive.sign_up(new("an na", ""), CLOSED).await;
        assert_eq!(fields(wrong_name), ["username"]);
        assert!(test.archive.is_new().await.unwrap());
    }

    async fn a_link_gives_one_new_password(database: TestDatabase) {
        let test = Test::new(database).await;
        let anna = with_address(&test, "anna", "Anna@example.org").await;
        let actor = test.actor(anna).await;
        let session = test.archive.start_session(&actor, HOUR).await.unwrap().unwrap();

        // The mail goes to the address of the account.
        let found = links(&test, " anna@EXAMPLE.org ").await;
        assert_eq!(found[0].email, "Anna@example.org");
        let (first, second) = (link(&test, "anna@example.org").await, &found[0].key);
        assert_eq!(test.archive.account_of_link(&first).await.unwrap().as_deref(), Some("anna"));
        // The secret part is no session, and a session is no link.
        let (_, secret) = first.split_once('-').unwrap();
        assert!(test.archive.by_session(secret).await.unwrap().is_none());
        assert!(!works(&test, &format!("{anna}-{session}")).await);

        // A weak password does not use the link up.
        for weak in ["short", "12345678", "password", "example1"] {
            let result = test.archive.renew_password(&first, weak.into()).await;
            assert!(matches!(result, Err(Error::Invalid(_))), "{weak}");
        }
        assert!(test.archive.by_session(&session).await.unwrap().is_some());

        let password = random_password();
        let renewed = test.archive.renew_password(&first, password.clone()).await.unwrap().unwrap();
        assert_eq!((&*renewed.username, renewed.needs_code), ("anna", false));
        assert!(matches!(check(&test.archive, "anna", &password).await, PasswordCheck::Right(_)));
        assert!(test.archive.by_session(&session).await.unwrap().is_none());
        for used in [&first, second] {
            assert!(!works(&test, used).await);
            let again = test.archive.renew_password(used, random_password()).await;
            assert!(again.unwrap().is_none());
        }
        assert!(matches!(check(&test.archive, "anna", &password).await, PasswordCheck::Right(_)));
    }

    async fn a_link_works_once_also_at_the_same_moment(database: TestDatabase) {
        let test = Test::new(database).await;
        with_address(&test, "anna", "anna@example.org").await;
        let link = link(&test, "anna@example.org").await;
        let mut requests = JoinSet::new();
        for _ in 0..4 {
            let (archive, link) = (test.archive.clone(), link.clone());
            requests.spawn(async move {
                let password = random_password();
                let result = archive.renew_password(&link, password.clone()).await;
                result.unwrap().map(|_| password)
            });
        }
        let passwords = requests.join_all().await;
        let [password] = &passwords.into_iter().flatten().collect::<Vec<_>>()[..] else {
            panic!("the link gave more or less than one password");
        };
        assert!(matches!(check(&test.archive, "anna", password).await, PasswordCheck::Right(_)));
    }

    async fn a_link_ends_with_what_it_was_made_for(database: TestDatabase) {
        let test = Test::new(database).await;
        let anna = with_address(&test, "anna", "anna@example.org").await;
        let bob = with_address(&test, "bob", "bob@example.org").await;
        let new_link = async || link(&test, "anna@example.org").await;
        let change = async |input| { test.change::<User>(anna, input).await; };

        let old = new_link().await;
        let (_, secret) = old.split_once('-').unwrap();
        for wrong in ["", "-", "x", &format!("{bob}-{secret}"), &format!("{anna}-"), secret] {
            assert!(!works(&test, wrong).await, "{wrong}");
        }
        assert!(works(&test, &old).await);
        test.sql("UPDATE depaper_sessions SET expires_at = 1").await;
        assert!(!works(&test, &old).await);
        assert!(test.archive.renew_password(&old, random_password()).await.unwrap().is_none());

        let old = new_link().await;
        change(UserInput { email: Some("new@example.org".into()), ..Default::default() }).await;
        assert!(!works(&test, &old).await);
        change(UserInput { email: Some("anna@example.org".into()), ..Default::default() }).await;

        let old = new_link().await;
        let password = Some(NewPassword::new(random_password()));
        change(UserInput { password, ..Default::default() }).await;
        assert!(!works(&test, &old).await);

        let old = new_link().await;
        change(UserInput { is_active: Some(false), ..Default::default() }).await;
        assert!(!works(&test, &old).await);
        assert!(links(&test, "anna@example.org").await.is_empty());
    }

    async fn only_people_get_a_link(database: TestDatabase) {
        let test = Test::new(database).await;
        let internal = with_address(&test, "consumer", "a@example.org").await;
        test.sql(&format!("UPDATE depaper_users SET is_internal = TRUE WHERE id = {internal}")).await;
        test.user("anna", &[]).await;
        for address in ["", " ", "a@example.org", "anna", "nobody@example.org", "a\0b", "%", "_@example.org"] {
            assert!(links(&test, address).await.is_empty(), "{address:?}");
        }
        for number in 0..7 {
            with_address(&test, &format!("child{number}"), "family@example.org").await;
        }
        let mut names = Vec::new();
        for link in links(&test, "family@example.org").await {
            names.extend(test.archive.account_of_link(&link.key).await.unwrap());
        }
        assert_eq!(names, ["child0", "child1", "child2", "child3", "child4"]);
    }

    async fn a_new_password_leaves_the_second_factor(database: TestDatabase) {
        let test = Test::new(database).await;
        let anna = with_address(&test, "anna", "anna@example.org").await;
        App::turn_on(&test, anna).await;
        let password = random_password();
        let link = link(&test, "anna@example.org").await;
        let renewed = test.archive.renew_password(&link, password.clone()).await;
        assert!(renewed.unwrap().unwrap().needs_code);
        let check = check(&test.archive, "anna", &password).await;
        assert!(matches!(check, PasswordCheck::NeedsCode(_)));
    }

    async fn the_first_new_password_shuts_out_who_signed_up(database: TestDatabase) {
        let test = Test::new(database).await;
        let archive = &test.archive;
        let strict = archive.clone().with_confirmation(true);
        // A stranger signs up with the address of Anna.
        let account = archive.sign_up(new("anna", "Anna@example.org"), OPEN).await;
        let account = account.unwrap().unwrap();
        let anna = account.actor.user_id().unwrap();
        let confirmation = account.confirmation.unwrap().key;
        let of_stranger = archive.token_of(anna).await.unwrap();

        let password = random_password();
        let link = link(&test, "anna@example.org").await;
        archive.renew_password(&link, password.clone()).await.unwrap().unwrap();
        assert!(archive.by_token(&of_stranger).await.unwrap().is_none());
        // The link has shown that the address belongs to the user.
        assert!(matches!(check(&strict, "anna", &password).await, PasswordCheck::Right(_)));
        assert!(archive.confirmation(&confirmation).await.unwrap().is_none());

        // From now on, the tokens are those of the user. An administrator vouches
        // for the address of other accounts.
        let bob = with_address(&test, "bob", "bob@example.org").await;
        for (id, name) in [(anna, "anna"), (bob, "bob")] {
            let token = archive.token_of(id).await.unwrap();
            let link = self::link(&test, &format!("{name}@example.org")).await;
            archive.renew_password(&link, random_password()).await.unwrap().unwrap();
            assert!(archive.by_token(&token).await.unwrap().is_some(), "{name}");
        }
    }

    async fn two_accounts_do_not_confirm_one_address(database: TestDatabase) {
        let test = Test::new(database).await;
        let strict = test.archive.clone().with_confirmation(true);
        let bob = with_address(&test, "bob", "bob@example.org").await;
        let account = visitor(&test, "anna", "anna@example.org").await;
        let token = test.archive.token_of(account.actor.user_id().unwrap()).await.unwrap();
        test.sql(&format!(
            "INSERT INTO depaper_user_email_addresses (user_id, email, is_primary, is_confirmed) \
             VALUES ({bob}, 'anna@example.org', FALSE, TRUE)"
        )).await;
        let password = random_password();
        let link = link(&test, "anna@example.org").await;
        assert!(strict.renew_password(&link, password.clone()).await.unwrap().is_some());
        assert!(test.archive.by_token(&token).await.unwrap().is_none());
        assert!(matches!(check(&strict, "anna", &password).await, PasswordCheck::Unconfirmed(_)));
    }

    async fn a_token_needs_the_password_of_this_moment(database: TestDatabase) {
        let test = Test::new(database).await;
        let (anna, password) = test.user("anna", &[]).await;
        let PasswordCheck::Right(actor) = check(&test.archive, "anna", &password).await else {
            panic!("the password is wrong");
        };
        let token = test.archive.token_for(&actor).await.unwrap().unwrap();
        assert_eq!(test.archive.token_of(anna).await.unwrap(), token);
        // The check of the password was before the change, and the token comes
        // after it.
        test.sql("DELETE FROM depaper_api_tokens").await;
        let password = Some(NewPassword::new(random_password()));
        test.change::<User>(anna, UserInput { password, ..Default::default() }).await;
        assert!(test.archive.token_for(&actor).await.unwrap().is_none());
    }

    /// An administrator helps, and a stranger with an open session has a request on its way.
    async fn a_request_from_before_a_new_password_changes_nothing(database: TestDatabase) {
        let test = Test::new(database).await;
        let archive = &test.archive;
        let (anna, _) = test.user("anna", &[]).await;
        let token = archive.token_of(anna).await.unwrap();
        let of_admin = random_password();
        let password = Some(NewPassword::new(of_admin.clone()));
        let new_password = UserInput { password, ..Default::default() };
        let turned_off = UserInput { is_active: Some(false), ..Default::default() };
        for help in [new_password, turned_off] {
            let stranger = test.actor(anna).await;
            test.change::<User>(anna, help).await;
            let of_stranger = Some(NewPassword::new(random_password()));
            for input in [
                ProfileInput { password: of_stranger, ..Default::default() },
                ProfileInput { email: Some("eve@example.org".into()), ..Default::default() },
            ] {
                let result = archive.change_profile(&stranger, input).await;
                assert!(matches!(result, Err(Error::SignInEnded)), "{:?}", result.is_ok());
            }
            assert!(matches!(archive.renew_token(&stranger).await, Err(Error::SignInEnded)));
            assert!(matches!(archive.unlink(&stranger, 1, true, &[]).await, Err(Error::SignInEnded)));
            let result = archive.turn_on_second_factor(&stranger, "", "").await;
            assert!(matches!(result, Err(Error::SignInEnded)));
            let result = archive.turn_off_second_factor(&stranger).await;
            assert!(matches!(result, Err(Error::SignInEnded)));
        }
        assert_eq!(archive.token_of(anna).await.unwrap(), token);
        assert_eq!(user(&test, anna).await.email, "");
        let active = UserInput { is_active: Some(true), ..Default::default() };
        test.change::<User>(anna, active).await;
        assert!(matches!(check(archive, "anna", &of_admin).await, PasswordCheck::Right(_)));
    }

    /// Somebody can write the address of another person into the own profile.
    async fn an_address_that_a_user_chooses_only_matters_for_the_token(database: TestDatabase) {
        let test = Test::new(database).await;
        let archive = &test.archive;
        let strict = archive.clone().with_confirmation(true);
        let choose = async |id: i64, email: &str| {
            let input = ProfileInput { email: Some(email.into()), ..Default::default() };
            archive.change_profile(&test.actor(id).await, input).await.unwrap()
        };
        let (eve, password) = test.user("eve", &[]).await;
        let Some(waiting) = choose(eve, "Anna@example.org").await else {
            panic!("the address waits for nothing");
        };
        assert_eq!((&*waiting.username, &*waiting.email), ("eve", "Anna@example.org"));
        // A typing mistake shuts nobody out.
        assert!(matches!(check(&strict, "eve", &password).await, PasswordCheck::Right(_)));
        choose(eve, "typo@example.org").await.unwrap();
        choose(eve, "Anna@example.org").await.unwrap();
        visitor(&test, "typo", "TYPO@example.org").await;
        for is_still_valid in [false, true] {
            let token = archive.token_of(eve).await.unwrap();
            let link = link(&test, "anna@example.org").await;
            archive.renew_password(&link, random_password()).await.unwrap().unwrap();
            assert_eq!(archive.by_token(&token).await.unwrap().is_some(), is_still_valid);
        }
        // The link above has confirmed the address. The way back to it needs no other one.
        assert!(archive.confirmation(&waiting.key).await.unwrap().is_none());
        let other = choose(eve, "eve@example.org").await.unwrap();
        let taken = archive.sign_up(new("second", "ANNA@example.org"), OPEN).await;
        assert_eq!(fields(taken), ["email"]);
        assert!(choose(eve, "anna@example.org").await.is_none());
        assert!(choose(eve, "").await.is_none());
        assert!(!archive.confirm_address(&other.key).await.unwrap());
        let again = choose(eve, "eve@example.org").await.unwrap();
        assert!(archive.confirm_address(&again.key).await.unwrap());

        // An account that has never confirmed anything still has to.
        let bob = new("bob", "bob@example.org");
        let password = bob.password.clone();
        let account = archive.sign_up(bob, OPEN).await.unwrap().unwrap();
        let bob = account.actor.user_id().unwrap();
        let waiting = choose(bob, "bert@example.org").await.unwrap();
        assert!(matches!(check(&strict, "bob", &password).await, PasswordCheck::Unconfirmed(_)));
        assert!(strict.confirm_address(&waiting.key).await.unwrap());
        assert!(choose(bob, "robert@example.org").await.is_some());
        assert!(matches!(check(&strict, "bob", &password).await, PasswordCheck::Right(_)));
    }

    async fn somebody_who_signed_up_confirms_the_address(database: TestDatabase) {
        let test = Test::new(database).await;
        let archive = test.archive.clone().with_secret_key(&random_password());
        let strict = archive.clone().with_confirmation(true);
        // Nobody asks for the address that an administrator has set.
        let (admin, admin_password) = test.user("admin", &[]).await;
        let input = UserInput { email: Some("admin@example.org".into()), ..Default::default() };
        test.change::<User>(admin, input).await;
        assert!(matches!(check(&strict, "admin", &admin_password).await, PasswordCheck::Right(_)));

        let anna = new("anna", "Anna@example.org");
        let password = anna.password.clone();
        let account = strict.sign_up(anna, OPEN).await.unwrap().unwrap();
        let Some(Confirmation { username, email, key, .. }) = account.confirmation else {
            panic!("the address waits for nothing");
        };
        assert_eq!((&*username, &*email), ("anna", "Anna@example.org"));
        let PasswordCheck::Unconfirmed(again) = check(&strict, "anna", &password).await else {
            panic!("the address was not necessary");
        };
        assert_eq!(again.email, "Anna@example.org");
        assert!(matches!(check(&strict, "anna", "wrong").await, PasswordCheck::Wrong));
        // With other settings, the address can wait.
        assert!(matches!(check(&archive, "anna", &password).await, PasswordCheck::Right(_)));

        let other = strict.sign_up(new("bob", "bob@example.org"), OPEN).await.unwrap().unwrap();
        let bob = other.confirmation.unwrap().key;
        let anna = account.actor.user_id().unwrap();
        let (_, of_bob) = bob.split_once('-').unwrap();
        let (_, of_anna) = key.split_once('-').unwrap();
        let (end, signature) = of_anna.split_once('-').unwrap();
        let later: i64 = end.parse::<i64>().unwrap() + 1;
        for wrong in [
            String::new(),
            format!("{anna}-{of_bob}"),
            format!("{anna}-{later}-{signature}"),
            format!("{admin}-{of_anna}"),
        ] {
            assert!(!strict.confirm_address(&wrong).await.unwrap(), "{wrong}");
        }
        let other_server = test.archive.clone().with_secret_key(&random_password());
        assert!(!other_server.confirm_address(&key).await.unwrap());

        // Looking at the link changes nothing. Some mail servers do that.
        assert_eq!(strict.confirmation(&key).await.unwrap().unwrap().username, "anna");
        assert!(matches!(check(&strict, "anna", &password).await, PasswordCheck::Unconfirmed(_)));
        assert!(strict.confirm_address(&key).await.unwrap());
        assert!(matches!(check(&strict, "anna", &password).await, PasswordCheck::Right(_)));
        assert!(strict.confirmation(&key).await.unwrap().is_none());
        assert!(!strict.confirm_address(&key).await.unwrap());
        assert!(matches!(
            check(&strict, "bob", "wrong").await,
            PasswordCheck::Wrong
        ));

        // The link for an address that the account does not have anymore.
        let input = UserInput { email: Some("new@example.org".into()), ..Default::default() };
        test.change::<User>(other.actor.user_id().unwrap(), input).await;
        assert!(!strict.confirm_address(&bob).await.unwrap());
        let without = strict.sign_up(new("carl", ""), OPEN).await.unwrap().unwrap();
        assert!(without.confirmation.is_none());
    }
}

/// Two first visitors have both seen that nobody has an account, and none of
/// them has written anything. The lock of a group that both join keeps them
/// there.
async fn two_at_the_same_point(system: System) {
    let test = Test::new(TestDatabase::create(system).await).await;
    test.group("new", &[]).await;
    let mut transaction = test.database.begin().await.unwrap();
    let group = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new("depaper_groups"))
        .lock(LockType::Update)
        .take();
    let _: (i64,) = transaction.fetch_one(&group).await.unwrap();
    let mut visitors = JoinSet::new();
    for name in ["anna", "eve"] {
        let archive = test.archive.clone();
        visitors.spawn(async move {
            let groups = ["new".into()];
            let rules = SignUpRules {
                groups: &groups,
                ..CLOSED
            };
            archive.sign_up(new(name, ""), rules).await.unwrap()
        });
    }
    test.wait_for_locks(2).await;
    transaction.commit().await.unwrap();
    let accounts: Vec<_> = visitors.join_all().await.into_iter().flatten().collect();
    assert_eq!(accounts.len(), 1);
    assert!(accounts[0].is_first);
    assert_eq!(users(&test).await, 1);
}

/// Two requests with one link are between their lock on the account and the end
/// of the link, because somebody else holds the row of the link. They must take
/// turns and not wait for each other.
async fn one_link_twice_at_the_same_point(system: System) {
    let test = Test::new(TestDatabase::create(system).await).await;
    with_address(&test, "anna", "anna@example.org").await;
    let link = link(&test, "anna@example.org").await;
    let row = Query::select()
        .column(Alias::new("user_id"))
        .from(Alias::new("depaper_sessions"))
        .lock(LockType::Update)
        .take();
    let mut transaction = test.database.begin().await.unwrap();
    let _: (i64,) = transaction.fetch_one(&row).await.unwrap();
    let mut requests = JoinSet::new();
    for _ in 0..2 {
        let (archive, link) = (test.archive.clone(), link.clone());
        requests.spawn(async move { archive.renew_password(&link, random_password()).await });
    }
    test.wait_for_locks(2).await;
    transaction.commit().await.unwrap();
    let results = requests.join_all().await;
    let renewed = results.into_iter().filter_map(Result::unwrap);
    assert_eq!(renewed.count(), 1);
}

#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn postgres_has_one_first_account() {
    two_at_the_same_point(System::Postgres).await;
}

#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn mariadb_has_one_first_account() {
    two_at_the_same_point(System::MariaDb).await;
}

#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn two_requests_with_one_link_take_turns_with_postgres() {
    one_link_twice_at_the_same_point(System::Postgres).await;
}

#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn two_requests_with_one_link_take_turns_with_mariadb() {
    one_link_twice_at_the_same_point(System::MariaDb).await;
}
