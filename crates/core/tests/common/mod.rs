//! An archive in a new database, on each supported system.

#![allow(dead_code, reason = "not every test file needs everything")]

pub mod app;
#[path = "../../../database/tests/common/mod.rs"]
mod database;

use depaper_core::{
    Actor, Archive, DocumentType, Found, Grants, GrantsInput, GroupInput, Holders, HoldersInput,
    LabelInput, NewPassword, Object, Page, PasswordCheck, Selection, SharingInput, User, UserInput,
};
use depaper_database::Database;
use depaper_database::sea_query::{Alias, Query};

pub use database::{TestDatabase, ptah, random_password};

/// The archive, and an administrator for the preparation of a test.
pub struct Test {
    pub archive: Archive,
    pub system: Actor,
    pub database: Database,
    raw: TestDatabase,
}

impl Test {
    pub async fn new(raw: TestDatabase) -> Self {
        let database = database::prepare(&raw.settings, &ptah().await, "0")
            .await
            .unwrap();
        Self {
            archive: Archive::new(database.clone()),
            system: Actor::system(),
            database,
            raw,
        }
    }

    pub async fn sql(&self, statement: &str) {
        self.raw.run_sql(statement).await;
    }

    /// The owners of all rows of a table.
    pub async fn owners(&self, table: &str) -> Vec<Option<i64>> {
        let mut connection = self.database.connection().await.unwrap();
        let owners = Query::select()
            .column(Alias::new("owner_id"))
            .from(Alias::new(table))
            .take();
        let owners: Vec<(Option<i64>,)> = connection.fetch_all(&owners).await.unwrap();
        owners.into_iter().map(|(owner,)| owner).collect()
    }

    /// A user with these permissions, and a password that the test can use.
    pub async fn user(&self, name: &str, permissions: &[&str]) -> (i64, String) {
        let password = random_password();
        let input = UserInput {
            username: Some(name.into()),
            permissions: Some(permissions.iter().map(ToString::to_string).collect()),
            password: Some(NewPassword::new(password.clone())),
            ..Default::default()
        };
        let user = self.create::<User>(input).await;
        (user.object.id, password)
    }

    /// The user as after a sign-in, with the rights of this moment.
    pub async fn actor(&self, user: i64) -> Actor {
        let token = self.archive.token_of(user).await.unwrap();
        self.archive.by_token(&token).await.unwrap().unwrap()
    }

    pub async fn create<T: Object>(&self, input: T::Input) -> Found<T> {
        let sharing = SharingInput {
            owner: Some(None),
            grants: None,
        };
        let written = self.archive.create(&self.system, input, sharing).await;
        written.unwrap().shown().unwrap()
    }

    pub async fn group(&self, name: &str, permissions: &[&str]) -> i64 {
        let input = GroupInput {
            name: Some(name.into()),
            permissions: Some(permissions.iter().map(ToString::to_string).collect()),
        };
        self.create::<depaper_core::Group>(input).await.object.id
    }

    /// Puts a user into groups, and removes the user from all others.
    pub async fn join(&self, user: i64, groups: &[i64]) {
        let input = UserInput {
            groups: Some(groups.into()),
            ..Default::default()
        };
        self.change::<User>(user, input).await;
    }

    pub async fn change<T: Object>(&self, id: i64, input: T::Input) -> Found<T> {
        let object = self.archive.open::<T>(&self.system, id).await.unwrap();
        let saved = object.save(input, SharingInput::default(), false).await;
        saved.unwrap().shown().unwrap()
    }

    pub async fn document_type(&self, name: &str, sharing: SharingInput) -> i64 {
        let written = self
            .archive
            .create::<DocumentType>(&self.system, named(name), sharing);
        written.await.unwrap().shown().unwrap().object.label.id
    }

    pub async fn password_is_right(&self, name: &str, password: &str) -> bool {
        let check = self.archive.check_password(name, password, None);
        let check = check.await.unwrap();
        matches!(check, PasswordCheck::Right(_))
    }
}

pub fn named(name: &str) -> LabelInput {
    LabelInput {
        name: Some(name.into()),
        ..Default::default()
    }
}

pub fn owned_by(owner: Option<i64>) -> SharingInput {
    SharingInput {
        owner: Some(owner),
        grants: None,
    }
}

pub fn everything<T>() -> Selection<T> {
    Selection {
        filters: Vec::new(),
        order: Vec::new(),
        page: Page::Number(1),
        page_size: 1000,
        with_all_ids: true,
        with_grants: true,
    }
}

pub fn holders(users: &[i64], groups: &[i64]) -> Holders {
    Holders {
        users: users.into(),
        groups: groups.into(),
    }
}

/// Input that replaces both lists.
pub fn all_of(holders: &Holders) -> HoldersInput {
    HoldersInput {
        users: Some(holders.users.clone()),
        groups: Some(holders.groups.clone()),
    }
}

pub fn grants(view: Holders, change: Holders) -> Grants {
    Grants { view, change }
}

pub fn input(grants: &Grants) -> GrantsInput {
    GrantsInput {
        view: all_of(&grants.view),
        change: all_of(&grants.change),
    }
}
