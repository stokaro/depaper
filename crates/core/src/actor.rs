use std::collections::BTreeSet;
use std::fmt;
use std::net::IpAddr;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query, UnionType};
use depaper_database::{Connection, FromRow};
use depaper_texts::Text;

use crate::{Action, Error, Kind, Right, escaped, right};

/// Who asks for something. Each function that reads or changes objects takes an
/// actor.
///
/// The functions that check a password, a token or a session return the actor
/// of the user. Schedules and commands act as the system.
#[derive(Clone)]
pub struct Actor {
    who: Who,
    address: Option<IpAddr>,
}

#[derive(Clone)]
enum Who {
    System,
    User(User),
}

#[derive(Clone)]
struct User {
    id: i64,
    name: String,
    is_staff: bool,
    is_superuser: bool,
    password_hash: String,
    codes: BTreeSet<String>,
}

#[derive(FromRow)]
struct Account {
    username: String,
    is_staff: bool,
    is_superuser: bool,
    password_hash: String,
}

impl Actor {
    fn new(who: Who) -> Self {
        Self { who, address: None }
    }

    /// The same actor with the address that the request came from. The history
    /// keeps it.
    #[must_use]
    pub fn at(self, address: Option<IpAddr>) -> Self {
        Self { address, ..self }
    }

    pub(crate) fn address(&self) -> Option<IpAddr> {
        self.address
    }

    /// The server itself. It may do everything. Never use it for a request.
    pub fn system() -> Self {
        Self::new(Who::System)
    }

    /// The user with the permissions of this moment. An account that nobody can
    /// sign in with gives none.
    pub(crate) async fn of_user(
        connection: &mut Connection,
        id: i64,
    ) -> Result<Option<Self>, Error> {
        let account = Query::select()
            .columns(["username", "is_staff", "is_superuser", "password_hash"].map(Alias::new))
            .from(Alias::new("depaper_users"))
            .and_where(Expr::col(Alias::new("id")).eq(id))
            .and_where(Expr::col(Alias::new("is_active")).eq(true))
            .and_where(Expr::col(Alias::new("is_internal")).eq(false))
            .take();
        let Some(account) = connection.fetch_optional::<Account>(&account).await? else {
            return Ok(None);
        };
        Ok(Some(Self::new(Who::User(User {
            id,
            name: account.username,
            is_staff: account.is_staff,
            is_superuser: account.is_superuser,
            password_hash: account.password_hash,
            codes: codes_of(connection, id).await?,
        }))))
    }

    /// Whoever reads the messages of a task with this owner. A task without an
    /// owner is there for everybody, so its messages tell only what everybody
    /// can see.
    pub(crate) async fn for_messages(
        connection: &mut Connection,
        owner: Option<i64>,
    ) -> Result<Self, Error> {
        if let Some(owner) = owner
            && let Some(actor) = Self::of_user(connection, owner).await?
        {
            return Ok(actor);
        }
        // No account has this number.
        Ok(Self::new(Who::User(User {
            id: 0,
            name: String::new(),
            is_staff: false,
            is_superuser: false,
            password_hash: String::new(),
            codes: BTreeSet::from([Right::To(Action::View, Kind::Document).code()]),
        })))
    }

    /// The ID of the user, or nothing for the system.
    pub fn user_id(&self) -> Option<i64> {
        match &self.who {
            Who::System => None,
            Who::User(user) => Some(user.id),
        }
    }

    /// The name of the user, or nothing for the system.
    pub fn name(&self) -> Option<&str> {
        match &self.who {
            Who::System => None,
            Who::User(user) => Some(&user.name),
        }
    }

    /// The ID of the user, and the hash of the password at the time of the
    /// sign-in.
    pub(crate) fn account(&self) -> Option<(i64, &str)> {
        match &self.who {
            Who::System => None,
            Who::User(user) => Some((user.id, &user.password_hash)),
        }
    }

    pub fn is_superuser(&self) -> bool {
        match &self.who {
            Who::System => true,
            Who::User(user) => user.is_superuser,
        }
    }

    /// Whether the actor may see the logs and the status of the system.
    pub fn is_staff(&self) -> bool {
        match &self.who {
            Who::System => true,
            Who::User(user) => user.is_staff,
        }
    }

    /// Whether the actor has a global permission.
    pub fn may(&self, right: Right) -> bool {
        self.has_code(&right.code())
    }

    pub(crate) fn has_code(&self, code: &str) -> bool {
        match &self.who {
            Who::System => true,
            Who::User(user) => user.is_superuser || user.codes.contains(code),
        }
    }

    pub fn require(&self, right: Right) -> Result<(), Error> {
        match self.may(right) {
            true => Ok(()),
            false => {
                let permission = right.code();
                Err(Error::Forbidden(Text::PermissionNeeded { permission }))
            }
        }
    }

    /// For what shows something about the objects of all users, such as the log.
    pub fn require_staff(&self) -> Result<(), Error> {
        match self.is_staff() {
            true => Ok(()),
            false => Err(Error::Forbidden(Text::StaffNeeded)),
        }
    }

    /// The user whose view of single objects has limits.
    pub(crate) fn limited_user(&self) -> Option<i64> {
        self.user_id().filter(|_| !self.is_superuser())
    }

    /// The codes of all global permissions, without the name of their part. For a
    /// superuser, the list has some codes twice, because two parts of the
    /// reference have a `logentry`.
    pub fn codes(&self) -> Vec<String> {
        match &self.who {
            Who::User(user) if !user.is_superuser => right::in_order(&user.codes),
            _ => right::all().map(|(_, code)| code).collect(),
        }
    }
}

/// The permissions of a user, direct ones and those of the groups.
pub(crate) async fn codes_of(
    connection: &mut Connection,
    user: i64,
) -> Result<BTreeSet<String>, Error> {
    let code = Alias::new("code");
    let groups = Query::select()
        .column(Alias::new("group_id"))
        .from(Alias::new("depaper_user_groups"))
        .and_where(Expr::col(Alias::new("user_id")).eq(user))
        .take();
    let of_groups = Query::select()
        .column(code.clone())
        .from(Alias::new("depaper_group_permissions"))
        .and_where(Expr::col(Alias::new("group_id")).in_subquery(groups))
        .take();
    let codes = Query::select()
        .column(code)
        .from(Alias::new("depaper_user_permissions"))
        .and_where(Expr::col(Alias::new("user_id")).eq(user))
        .union(UnionType::Distinct, of_groups)
        .take();
    let codes: Vec<(String,)> = connection.fetch_all(&codes).await?;
    Ok(codes.into_iter().map(|(code,)| code).collect())
}

impl fmt::Debug for Actor {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.who {
            Who::System => formatter.write_str("system"),
            Who::User(user) => write!(formatter, "user {} ({})", user.id, escaped(&user.name)),
        }
    }
}
