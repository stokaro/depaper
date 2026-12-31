use std::collections::BTreeMap;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_database::{Connection, FromRow, folded, sort_key};
use depaper_texts::Text;

use crate::account_log::{self, Did};
use crate::group::{check_codes, codes, replace, require_added};
use crate::object::{Change, lock_rows};
use crate::preferences::{self, Holder};
use crate::{
    Actor, Archive, Column, Editable, Error, Filter, Kind, Object, Order, Problems, Reading,
    TextMatch, now, password, right, session, sharing, workflow,
};

/// An account of a person.
#[derive(Clone, Debug, FromRow)]
pub struct User {
    pub id: i64,
    pub username: String,
    pub email: String,
    pub first_name: String,
    pub last_name: String,
    pub is_active: bool,
    pub is_staff: bool,
    pub is_superuser: bool,
    /// Microseconds since 1970.
    pub joined_at: i64,
    pub has_second_factor: bool,
    #[sqlx(skip)]
    pub groups: Vec<i64>,
    /// The codes that the user has without a group.
    #[sqlx(skip)]
    pub permissions: Vec<String>,
    /// The codes with the name of their part: from the groups, or all of them
    /// for a superuser.
    #[sqlx(skip)]
    pub inherited_permissions: Vec<String>,
    /// Only for a new password. No query reads it.
    #[sqlx(skip)]
    pub(crate) new_password: Option<password::Hash>,
}

#[derive(Clone, Default)]
pub struct UserInput {
    pub username: Option<String>,
    /// Allows a name that breaks the rule for new users. It is for the settings
    /// of an existing installation.
    pub has_any_name: bool,
    pub email: Option<String>,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub is_active: Option<bool>,
    pub is_staff: Option<bool>,
    pub is_superuser: Option<bool>,
    pub joined_at: Option<i64>,
    pub groups: Option<Vec<i64>>,
    pub permissions: Option<Vec<String>>,
    /// The new password. A new user without one cannot sign in with one.
    pub password: Option<NewPassword>,
}

/// A password that somebody chose. The rules and the hash follow before the
/// account changes.
#[derive(Clone)]
pub struct NewPassword(Password);

#[derive(Clone)]
enum Password {
    Text { text: String, has_rules: bool },
    Hash(password::Hash),
}

impl NewPassword {
    pub fn new(text: String) -> Self {
        Self(Password::Text {
            text,
            has_rules: true,
        })
    }

    /// For somebody who runs a command on the server and insists on it.
    pub(crate) fn without_rules(text: String) -> Self {
        Self(Password::Text {
            text,
            has_rules: false,
        })
    }
}

impl User {
    pub const BY_NAME: Order<Self> = Order::by("username_sort");

    pub fn with_name(name: TextMatch) -> Filter<Self> {
        Filter::text("username_fold", name)
    }

    /// Whether the account can do everything, and somebody can sign in with it.
    fn is_administrator(&self) -> bool {
        self.is_superuser && self.is_active
    }

    /// Without any superuser, only somebody with access to the server can repair
    /// the accounts. So the last one keeps its rights until there is another.
    async fn keep_a_superuser(
        &self,
        connection: &mut Connection,
        new: Option<&Self>,
    ) -> Result<(), Error> {
        if !self.is_administrator() || new.is_some_and(Self::is_administrator) {
            return Ok(());
        }
        if Self::other_administrator(connection, self.id).await? {
            return Ok(());
        }
        let field = match new {
            None => "error",
            Some(new) if !new.is_superuser => "is_superuser",
            Some(_) => "is_active",
        };
        Err(Problems::one(field, Text::LastSuperuser).into())
    }

    pub(crate) async fn other_administrator(
        connection: &mut Connection,
        user: i64,
    ) -> Result<bool, Error> {
        let others = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new("depaper_users"))
            .and_where(Expr::col(Alias::new("is_superuser")).eq(true))
            .and_where(Expr::col(Alias::new("is_active")).eq(true))
            .and_where(Expr::col(Alias::new("is_internal")).eq(false))
            .and_where(Expr::col(Alias::new("id")).ne(user))
            .take();
        // A locking scan can wait for an ordinary user. Lock only the
        // candidates and check their rights again under the locks.
        let candidates = connection.fetch_all::<(i64,)>(&others).await?;
        let ids: Vec<_> = candidates.into_iter().map(|(id,)| id).collect();
        let active = lock_rows::<(i64,)>(connection, &others, &ids).await?;
        Ok(!active.is_empty())
    }

    /// Who the password must not be similar to.
    fn personal(&self) -> [&str; 4] {
        [
            &self.username,
            &self.first_name,
            &self.last_name,
            &self.email,
        ]
    }
}

/// How many characters the name of an account has at most.
pub(crate) const LONGEST_NAME: usize = 150;

/// Whether a new user can have this name.
pub fn is_username(name: &str) -> bool {
    let allowed = |character: char| character.is_alphanumeric() || "@.+-_".contains(character);
    is_possible_username(name) && name.chars().all(allowed)
}

/// Whether an account with this name works. The sign-in ignores spaces around a
/// name.
pub(crate) fn is_possible_username(name: &str) -> bool {
    (1..=LONGEST_NAME).contains(&name.chars().count())
        && name.trim() == name
        && !name.contains(char::is_control)
}

impl Archive {
    /// The account of the actor. Seeing the own account needs no permission.
    pub async fn own_account(&self, actor: &Actor) -> Result<User, Error> {
        let id = actor.user_id().ok_or(Error::NotFound)?;
        let account = self.get::<User>(&Actor::system(), id, false).await?;
        Ok(account.object)
    }
}

impl Object for User {
    const KIND: Kind = Kind::User;
    type Details = ();

    fn columns(_: &Actor) -> Vec<Column> {
        let has_factor = Query::select()
            .expr(Expr::val(1))
            .from(Alias::new("depaper_second_factors"))
            .and_where(
                Expr::col((Alias::new("depaper_second_factors"), Alias::new("user_id")))
                    .equals((Alias::new("depaper_users"), Alias::new("id"))),
            )
            .and_where(Expr::col(Alias::new("kind")).eq("totp"))
            .take();
        let has_factor = Expr::case(Expr::exists(has_factor), true).finally(false);
        let mut columns: Vec<_> = [
            "id",
            "username",
            "email",
            "first_name",
            "last_name",
            "is_active",
            "is_staff",
            "is_superuser",
            "joined_at",
        ]
        .map(|name| Column::stored(Self::KIND, name))
        .into();
        columns.push(Column::computed("has_second_factor", has_factor.into()));
        columns
    }

    fn id(&self) -> i64 {
        self.id
    }

    async fn complete(
        connection: &mut Connection,
        _: &Reading<'_, Self>,
        users: &mut [Self],
    ) -> Result<(), Error> {
        let ids: Vec<_> = users.iter().map(|user| user.id).collect();
        let mut permissions =
            codes(connection, "depaper_user_permissions", "user_id", &ids).await?;
        let of_users = connection
            .system()
            .id_in_set(Expr::col(Alias::new("user_id")), &ids);
        let members = Query::select()
            .columns(["user_id", "group_id"].map(Alias::new))
            .from(Alias::new("depaper_user_groups"))
            .and_where(of_users)
            .order_by(
                Alias::new("group_id"),
                depaper_database::sea_query::Order::Asc,
            )
            .take();
        let members: Vec<(i64, i64)> = connection.fetch_all(&members).await?;
        let mut groups: Vec<_> = members.iter().map(|(_, group)| *group).collect();
        groups.sort_unstable();
        groups.dedup();
        let of_groups = codes(connection, "depaper_group_permissions", "group_id", &groups).await?;
        let mut groups: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
        for (user, group) in members {
            groups.entry(user).or_default().push(group);
        }
        for user in users {
            user.permissions = permissions
                .remove(&user.id)
                .map(|codes| right::in_order(&codes))
                .unwrap_or_default();
            user.groups = groups.remove(&user.id).unwrap_or_default();
            user.inherited_permissions = match (user.is_active, user.is_superuser) {
                (false, _) => Vec::new(),
                (true, true) => right::all_with_parts(),
                (true, false) => {
                    let codes = user.groups.iter().filter_map(|group| of_groups.get(group));
                    right::with_parts(&codes.flatten().cloned().collect())
                }
            };
        }
        Ok(())
    }
}

impl Editable for User {
    const TAKEN: (&'static str, Text) = ("username", Text::UserNameTaken);
    type Input = UserInput;

    fn changed(old: Option<&Self>, input: UserInput) -> Result<Self, Problems> {
        let mut problems = Problems::default();
        let old = old.cloned();
        let is_new = old.is_none();
        let mut user = old.unwrap_or_else(|| Self {
            id: 0,
            username: String::new(),
            email: String::new(),
            first_name: String::new(),
            last_name: String::new(),
            is_active: true,
            is_staff: false,
            is_superuser: false,
            joined_at: now(),
            has_second_factor: false,
            groups: Vec::new(),
            permissions: Vec::new(),
            inherited_permissions: Vec::new(),
            new_password: None,
        });
        match input.username {
            // An old installation can have a name that breaks the rule.
            Some(name) if is_new || name != user.username => {
                let is_possible = match input.has_any_name {
                    true => is_possible_username(&name),
                    false => is_username(&name),
                };
                if !is_possible {
                    problems.add("username", Text::WrongUserName);
                }
                user.username = name;
            }
            Some(_) => {}
            None if is_new => problems.add("username", Text::FieldRequired),
            None => {}
        }
        check_codes(
            &mut problems,
            "user_permissions",
            input.permissions.as_deref(),
        );
        user.new_password = match input.password {
            Some(NewPassword(Password::Hash(hash))) => Some(hash),
            // `prepare` makes a hash of every text.
            Some(NewPassword(Password::Text { .. })) => {
                problems.add("password", Text::PasswordNotSaved);
                None
            }
            None => is_new.then(password::Hash::unusable),
        };
        user.email = input.email.unwrap_or(user.email);
        user.first_name = input.first_name.unwrap_or(user.first_name);
        user.last_name = input.last_name.unwrap_or(user.last_name);
        user.is_active = input.is_active.unwrap_or(user.is_active);
        user.is_staff = input.is_staff.unwrap_or(user.is_staff);
        user.is_superuser = input.is_superuser.unwrap_or(user.is_superuser);
        user.joined_at = input.joined_at.unwrap_or(user.joined_at);
        user.groups = input.groups.unwrap_or(user.groups);
        user.permissions = input.permissions.unwrap_or(user.permissions);
        problems.into_result(user)
    }

    fn values(&self) -> Vec<(&'static str, Expr)> {
        let mut values = vec![
            ("username", self.username.as_str().into()),
            ("username_sort", sort_key(&self.username).into()),
            ("username_fold", folded(&self.username).into()),
            ("email", self.email.as_str().into()),
            ("first_name", self.first_name.as_str().into()),
            ("last_name", self.last_name.as_str().into()),
            ("is_active", self.is_active.into()),
            ("is_staff", self.is_staff.into()),
            ("is_superuser", self.is_superuser.into()),
            ("is_internal", false.into()),
            ("joined_at", self.joined_at.into()),
        ];
        if let Some(hash) = &self.new_password {
            values.push(("password_hash", hash.as_str().into()));
        }
        values
    }

    async fn prepare(
        archive: &Archive,
        _: &Actor,
        old: Option<&Self>,
        input: &mut UserInput,
    ) -> Result<(), Error> {
        let Some(NewPassword(Password::Text { text, has_rules })) = &input.password else {
            return Ok(());
        };
        let (text, has_rules) = (text.clone(), *has_rules);
        // Nobody could sign in with it, see `Archive::check_password`.
        if text.contains('\0') {
            return Err(Problems::one("password", Text::CharacterZero).into());
        }
        // The rules compare the password with the names after the change.
        let without_password = UserInput {
            password: None,
            ..input.clone()
        };
        let user = Self::changed(old, without_password)?;
        if has_rules && let Some(message) = password::problem(&text, &user.personal()) {
            return Err(Problems::one("password", message).into());
        }
        let hash = archive.passwords().hash(text).await?;
        input.password = Some(NewPassword(Password::Hash(hash)));
        Ok(())
    }

    async fn check(
        connection: &mut Connection,
        actor: &Actor,
        old: Option<&Self>,
        new: Option<&Self>,
    ) -> Result<(), Error> {
        if let Some(new) = new {
            // Whoever manages accounts does not need the right to see groups.
            Actor::system()
                .check_references(connection, "groups", Kind::Group, &[], &new.groups)
                .await?
                .into_result(())?;
        }
        let forbidden = |message| Err(Error::Forbidden(message));
        if !actor.is_superuser() && old.is_some_and(|user| user.is_superuser) {
            return forbidden(Text::SuperuserProtected);
        }
        if let Some(old) = old {
            old.keep_a_superuser(connection, new).await?;
        }
        if actor.is_superuser() {
            return Ok(());
        }
        let Some(new) = new else {
            return Ok(());
        };
        let state = |user: &Self| (user.is_superuser, user.is_staff);
        if old.map_or((false, false), state) != state(new) {
            return forbidden(Text::RanksProtected);
        }
        let (old_groups, old_permissions) = match old {
            Some(user) => (&user.groups[..], &user.permissions[..]),
            None => (&[][..], &[][..]),
        };
        require_added(actor, old_permissions, &new.permissions)?;
        let mut added = new.groups.clone();
        added.retain(|group| !old_groups.contains(group));
        for codes in codes(connection, "depaper_group_permissions", "group_id", &added)
            .await?
            .into_values()
        {
            require_added(actor, &[], &codes.into_iter().collect::<Vec<_>>())?;
        }
        if !added.is_empty() && actor.has_less_than_groups(connection, &added).await? {
            return forbidden(Text::GroupHasMoreRights);
        }
        // With a new password, the actor could act as this user. A new address
        // leads to a new password, and a trusted proxy names a user only by the
        // name. An account that is active again has all its rights again.
        if let Some(old) = old
            && (new.new_password.is_some()
                || new.email != old.email
                || new.username != old.username
                || new.is_active && !old.is_active)
        {
            let codes = crate::actor::codes_of(connection, old.id).await?;
            let has_more = old.is_staff && !actor.is_staff()
                || codes.iter().any(|code| !actor.has_code(code))
                || actor.has_less_than_user(connection, old.id).await?;
            if has_more {
                return forbidden(Text::UserHasMoreRights);
            }
        }
        Ok(())
    }

    async fn save_parts(
        &self,
        Change { connection, .. }: &mut Change<'_>,
        id: i64,
        old: Option<&Self>,
    ) -> Result<(), Error> {
        let table = ("depaper_user_permissions", "user_id");
        replace(connection, table, id, "code", &self.permissions).await?;
        let table = ("depaper_user_groups", "user_id");
        replace(connection, table, id, "group_id", &self.groups).await?;
        if old.is_some() && (self.new_password.is_some() || !self.is_active) {
            session::end_all(connection, id).await?;
        }
        Ok(())
    }

    fn tell(actor: &Actor, old: &Self, new: &Self) {
        if new.new_password.is_some() {
            account_log::tell(actor, &new.username, Did::SetPassword);
            // A single edit can change both. The new address may belong to a stranger.
            crate::AccountChange::Password.record(old.id, &old.email);
        }
        if new.email != old.email {
            account_log::tell(actor, &new.username, Did::ChangeAddress);
            crate::AccountChange::Address.record(old.id, &old.email);
        }
    }

    async fn before_deletion(&self, change: &mut Change<'_>) -> Result<(), Error> {
        sharing::before_deletion_of_user(change.connection, self.id).await?;
        preferences::forget(change.connection, Holder::User, self.id).await?;
        // It tells the log what it did, so nothing after it may refuse.
        workflow::before_deletion(change, Self::KIND, vec![self.id]).await
    }
}
