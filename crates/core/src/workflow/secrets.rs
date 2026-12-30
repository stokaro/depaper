//! The passwords and the headers in the actions of workflows. The database has each
//! value encrypted alone, so their number and the names of the headers are readable
//! without the key. `docs/decisions/stored-secrets.md` has the reasons.

use std::collections::BTreeSet;
use std::convert::Infallible;
use std::fmt;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, LockType, Order, Query};
use depaper_database::{Connection, FromRow, counted, escaped};
use depaper_texts::Text;
use serde_json::{Map, Value};

use super::{WorkflowAction, WorkflowWebhook, may_change_workflows};
use crate::object::{Change, repeated};
use crate::secret::{CLEAR, Place, Seal, Unreadable, is_marked, is_sealed, some_of};
use crate::{Actor, Archive, Error, Kind, Secret, reasons};

pub(super) const WEBHOOKS: &str = "depaper_workflow_webhooks";

/// A column with secrets: a list or an object in JSON. Its values are sealed, or still in
/// clear text after a takeover.
#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Stored(Option<Value>);

impl From<Option<String>> for Stored {
    fn from(text: Option<String>) -> Self {
        // Depaper writes only JSON. Whatever else is there is a secret as a whole.
        Self(text.map(|text| serde_json::from_str(&text).unwrap_or(Value::String(text))))
    }
}

impl fmt::Debug for Stored {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("[hidden]")
    }
}

/// The secrets of an action for one reader, in the form of the API. It has no `Debug`,
/// because it can have them in clear text.
#[derive(Clone, PartialEq, Eq)]
pub struct ActionSecrets {
    /// A list, or `null`.
    pub passwords: Value,
    /// An object with the names of the headers, or `null`.
    pub headers: Value,
}

/// Which column it is, and what its values count for.
#[derive(Clone, Copy)]
enum Column<'a> {
    Passwords {
        action: i64,
    },
    /// A header counts only for the address of its webhook.
    Headers {
        webhook: i64,
        url: &'a str,
    },
}

impl Column<'_> {
    /// Where a value belongs. `names` are the keys that lead to it.
    fn place(self, names: &[String]) -> Place {
        let names = names.into();
        match self {
            Self::Passwords { action } => {
                let table = Kind::WorkflowAction.place().table;
                Place::new(table, action, "passwords", &[names])
            }
            Self::Headers { webhook, url } => {
                Place::new(WEBHOOKS, webhook, "headers", &[url.into(), names])
            }
        }
    }

    fn table(self) -> (&'static str, i64, &'static str) {
        match self {
            Self::Passwords { action } => (Kind::WorkflowAction.place().table, action, "passwords"),
            Self::Headers { webhook, .. } => (WEBHOOKS, webhook, "headers"),
        }
    }
}

/// Applies a function to each value in a list or an object, also in inner ones. The
/// function gets the keys that lead to the value.
fn each<E>(
    value: &Value,
    names: &mut Vec<String>,
    change: &mut impl FnMut(&Value, &[String]) -> Result<Value, E>,
) -> Result<Value, E> {
    match value {
        Value::Null => Ok(Value::Null),
        Value::Array(items) => {
            let items = items.iter().map(|item| each(item, names, change));
            items.collect::<Result<Vec<_>, _>>().map(Value::Array)
        }
        Value::Object(object) => {
            let mut changed = Map::new();
            for (name, value) in object {
                names.push(name.clone());
                let value = each(value, names, change);
                names.pop();
                changed.insert(name.clone(), value?);
            }
            Ok(Value::Object(changed))
        }
        value => change(value, names),
    }
}

/// Reads one value. The text behind the mark is JSON, because a header can also be a
/// number.
fn open(seal: &Seal, stored: &Value, place: &Place) -> Result<Value, Unreadable> {
    let Some(text) = stored.as_str().filter(|text| is_marked(text)) else {
        return Ok(stored.clone());
    };
    let opened = seal.open(text, place)?;
    let text = opened.expose();
    Ok(serde_json::from_str(text).unwrap_or_else(|_| text.into()))
}

/// A new value before it is sealed. The beginning keeps it apart from a sealed one, whatever
/// the client sent.
fn in_clear(value: &Value) -> Value {
    format!("{CLEAR}{value}").into()
}

/// The longest header, with its name. Web servers refuse longer ones.
const LONGEST_HEADER: usize = 8000;

/// Whether HTTP can send it. A line break in a value would begin another header.
fn is_header(name: &str, value: &Value) -> bool {
    let is_sign = |sign: u8| sign.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&sign);
    let is_value = match value {
        Value::String(text) => !text.chars().any(|sign| sign.is_control() && sign != '\t'),
        value => value.is_number() || value.is_boolean(),
    };
    let length = name.len() + value.as_str().map_or(0, str::len);
    !name.is_empty() && name.bytes().all(is_sign) && is_value && length <= LONGEST_HEADER
}

fn close(seal: &Seal, value: &Value, place: &Place) -> Result<Value, Error> {
    let secret = Secret::new(value.to_string());
    seal.close(&secret, place).map(Value::String)
}

impl Stored {
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_none()
    }

    /// The passwords that a client sent. Ten asterisks stand for the ones that are stored,
    /// because a client can have received nothing else. That works only for all of them
    /// together: among several passwords, nobody knows which one is meant.
    pub(super) fn passwords(&self, sent: Value) -> Result<Self, Text> {
        let items = match sent {
            Value::Null => return Ok(Self(None)),
            Value::Array(items) => items,
            _ => return Err(Text::NoList),
        };
        if !items.iter().all(Value::is_string) {
            return Err(Text::PasswordsMissing);
        }
        let masks = items.iter().filter(|item| *item == Secret::MASK).count();
        if masks == 0 {
            return Ok(Self(Some(items.iter().map(in_clear).collect())));
        }
        match &self.0 {
            Some(Value::Array(stored)) if [masks, stored.len()] == [items.len(); 2] => {
                Ok(self.clone())
            }
            _ => Err(Text::SecretsIncomplete),
        }
    }

    /// The same for the headers of a webhook. `self` are those for the same address, because
    /// a header counts only for the one that it was entered for.
    pub(super) fn headers(&self, sent: Value) -> Result<Self, Text> {
        let sent = match sent {
            Value::Null => return Ok(Self(None)),
            Value::Object(sent) => sent,
            _ => return Err(Text::NoObject),
        };
        if !sent.iter().all(|(name, value)| is_header(name, value)) {
            return Err(Text::WrongHeaders);
        }
        let is_mask = |value: &Value| value == Secret::MASK;
        if !sent.values().any(is_mask) {
            let headers = sent
                .iter()
                .map(|(name, value)| (name.clone(), in_clear(value)));
            return Ok(Self(Some(headers.collect())));
        }
        let stored = |name: &str| self.0.as_ref().and_then(|stored| stored.get(name)).cloned();
        let kept = sent.into_iter().map(|(name, value)| {
            let kept = stored(&name).filter(|_| is_mask(&value));
            kept.map(|kept| (name, kept))
        });
        let kept: Option<Map<_, _>> = kept.collect();
        kept.map(|kept| Self(Some(Value::Object(kept))))
            .ok_or(Text::SecretsIncomplete)
    }

    /// Whether there is a password, and none of them is blank.
    pub(super) fn has_passwords(&self) -> bool {
        let is_blank = |item: &Value| match item.as_str() {
            Some(text) if is_sealed(text) => false,
            Some(text) => serde_json::from_str::<String>(text.strip_prefix(CLEAR).unwrap_or(text))
                .is_ok_and(|text| text.trim().is_empty()),
            None => true,
        };
        let items = self.0.as_ref().and_then(Value::as_array);
        items.is_some_and(|items| !items.is_empty() && !items.iter().any(is_blank))
    }

    /// The values in clear text, to seal them for another place.
    fn opened(&self, seal: &Seal, column: Column<'_>) -> Result<Self, Unreadable> {
        let mut change = |value: &Value, names: &[String]| {
            open(seal, value, &column.place(names)).map(|value| in_clear(&value))
        };
        let value = self.0.as_ref();
        let opened = value.map(|value| each(value, &mut Vec::new(), &mut change));
        opened.transpose().map(Self)
    }

    /// What a reader gets. Without a key, somebody who may see the values gets the same
    /// as everybody else, and so do unreadable ones.
    fn shown(&self, seal: Option<&Seal>, column: Column<'_>) -> Value {
        let Some(value) = &self.0 else {
            return Value::Null;
        };
        let mut show = |value: &Value, names: &[String]| {
            let opened = seal.and_then(|seal| open(seal, value, &column.place(names)).ok());
            Ok::<_, Infallible>(opened.unwrap_or_else(|| Secret::MASK.into()))
        };
        match each(value, &mut Vec::new(), &mut show) {
            Ok(shown) => shown,
        }
    }

    fn in_clear(&self, seal: &Seal, column: Column<'_>) -> (Value, bool) {
        let mut is_whole = true;
        let mut read = |value: &Value, names: &[String]| {
            let opened = open(seal, value, &column.place(names));
            is_whole &= opened.is_ok();
            Ok::<_, Infallible>(opened.unwrap_or_default())
        };
        let value = self.0.as_ref().unwrap_or(&Value::Null);
        match each(value, &mut Vec::new(), &mut read) {
            Ok(value) => (value, is_whole),
        }
    }

    fn is_readable(&self, seal: &Seal, column: Column<'_>) -> bool {
        let mut check = |value: &Value, names: &[String]| open(seal, value, &column.place(names));
        let value = self.0.as_ref();
        value.is_none_or(|value| each(value, &mut Vec::new(), &mut check).is_ok())
    }

    fn is_sealed(&self) -> bool {
        let mut check = |value: &Value, _: &[String]| {
            let is_sealed = value.as_str().is_some_and(is_sealed);
            is_sealed.then_some(Value::Null).ok_or(())
        };
        let value = self.0.as_ref();
        value.is_none_or(|value| each(value, &mut Vec::new(), &mut check).is_ok())
    }

    /// The text for the database with all values sealed. A value that is sealed already
    /// stays as it is, also if nobody can read it.
    fn sealed(&self, seal: &Seal, column: Column<'_>) -> Result<Option<String>, Error> {
        let mut change = |value: &Value, names: &[String]| {
            let place = column.place(names);
            match open(seal, value, &place) {
                Ok(open) if !value.as_str().is_some_and(is_sealed) => close(seal, &open, &place),
                _ => Ok(value.clone()),
            }
        };
        let value = self.0.as_ref();
        let sealed = value.map(|value| each(value, &mut Vec::new(), &mut change));
        Ok(sealed.transpose()?.map(|value| value.to_string()))
    }
}

/// The backup reader has opened the whole field. Even a value that looks
/// like a database marker is a literal password or header at this point.
pub(crate) fn restored_secrets(
    seal: &Seal,
    id: i64,
    url: Option<&str>,
    values: &Value,
) -> Result<Value, Error> {
    let column = match url {
        Some(url) => Column::Headers { webhook: id, url },
        None => Column::Passwords { action: id },
    };
    each(values, &mut Vec::new(), &mut |value, names| {
        close(seal, value, &column.place(names))
    })
}

/// The passwords of an action in clear text, for an export. The second value says whether
/// all of them could be opened. The others are `null`.
pub(crate) fn passwords_in_clear(seal: &Seal, action: i64, stored: String) -> (Value, bool) {
    Stored::from(Some(stored)).in_clear(seal, Column::Passwords { action })
}

/// The same for the headers of a webhook.
pub(crate) fn headers_in_clear(
    seal: &Seal,
    webhook: i64,
    url: &str,
    stored: String,
) -> (Value, bool) {
    Stored::from(Some(stored)).in_clear(seal, Column::Headers { webhook, url })
}

/// The secrets of an action, with what they count for.
#[derive(FromRow)]
struct Secrets {
    action_id: i64,
    /// Empty for an action that was created alone.
    workflow: Option<String>,
    workflow_id: Option<i64>,
    #[sqlx(try_from = "Option<String>")]
    passwords: Stored,
    webhook_id: Option<i64>,
    url: Option<String>,
    #[sqlx(try_from = "Option<String>")]
    headers: Stored,
}

impl Secrets {
    /// The actions with a secret, or one of them.
    async fn read(connection: &mut Connection, action: Option<i64>) -> Result<Vec<Self>, Error> {
        let (actions, workflows) = (Kind::WorkflowAction.place(), Kind::Workflow.place());
        let webhook = |name| Expr::col((Alias::new(WEBHOOKS), Alias::new(name)));
        let mut rows = Query::select()
            .expr_as(Kind::WorkflowAction.column("id"), Alias::new("action_id"))
            .expr_as(Kind::Workflow.column("name"), Alias::new("workflow"))
            .expr(Kind::WorkflowAction.column("workflow_id"))
            .expr(Kind::WorkflowAction.column("passwords"))
            .expr_as(webhook("id"), Alias::new("webhook_id"))
            .expr(webhook("url"))
            .expr(webhook("headers"))
            .from(Alias::new(actions.table))
            .left_join(
                Alias::new(workflows.table),
                Kind::Workflow
                    .column("id")
                    .equals((Alias::new(actions.table), Alias::new("workflow_id"))),
            )
            .left_join(
                Alias::new(WEBHOOKS),
                webhook("action_id").equals((Alias::new(actions.table), Alias::new("id"))),
            )
            .order_by((Alias::new(actions.table), Alias::new("id")), Order::Asc)
            .take();
        match action {
            Some(id) => rows.and_where(Kind::WorkflowAction.column("id").eq(id)),
            None => rows.and_where(
                Kind::WorkflowAction
                    .column("passwords")
                    .is_not_null()
                    .or(webhook("headers").is_not_null()),
            ),
        };
        Ok(connection.fetch_all(&rows).await?)
    }

    fn columns(&self) -> impl Iterator<Item = (Column<'_>, &Stored)> {
        let action = self.action_id;
        let passwords = (Column::Passwords { action }, &self.passwords);
        let webhook = self.webhook_id.zip(self.url.as_deref());
        let headers =
            webhook.map(|(webhook, url)| (Column::Headers { webhook, url }, &self.headers));
        [passwords].into_iter().chain(headers)
    }

    /// For the log.
    fn place(&self) -> String {
        match (&self.workflow, self.workflow_id) {
            (Some(name), Some(id)) => format!("{} ({id})", escaped(name)),
            _ => format!("action {} without a workflow", self.action_id),
        }
    }
}

impl WorkflowAction {
    /// The same action without an ID, with its secrets in clear text. So they can be sealed
    /// for another one.
    pub(super) fn to_model(&self, seal: &Seal) -> Result<Self, Unreadable> {
        let mut model = self.clone();
        let passwords = Column::Passwords { action: self.id };
        model.passwords = self.passwords.opened(seal, passwords)?;
        if let Some(webhook) = &mut model.webhook {
            let (id, url) = (webhook.id, webhook.url.clone());
            let headers = Column::Headers {
                webhook: id,
                url: &url,
            };
            webhook.headers = webhook.headers.opened(seal, headers)?;
            webhook.id = 0;
        }
        if let Some(email) = &mut model.email {
            email.id = 0;
        }
        (model.id, model.workflow_id) = (0, None);
        Ok(model)
    }

    /// Writes the passwords of the action with this ID.
    pub(super) async fn write_passwords(
        &self,
        change: &mut Change<'_>,
        id: i64,
    ) -> Result<(), Error> {
        write(change, &self.passwords, Column::Passwords { action: id }).await
    }
}

impl WorkflowWebhook {
    /// Abort a delivery if even one stored header cannot be opened.
    pub(super) fn delivery_headers(&self, seal: &Seal) -> Option<Value> {
        let column = Column::Headers {
            webhook: self.id,
            url: &self.url,
        };
        let (headers, complete) = self.headers.in_clear(seal, column);
        complete.then_some(headers)
    }

    /// Writes the headers of the webhook with this ID.
    pub(super) async fn write_headers(
        &self,
        change: &mut Change<'_>,
        id: i64,
    ) -> Result<(), Error> {
        let column = Column::Headers {
            webhook: id,
            url: &self.url,
        };
        write(change, &self.headers, column).await
    }
}

/// Seals what is not sealed yet, and writes all of it. Nothing needs the key if there is no
/// secret.
async fn write(change: &mut Change<'_>, stored: &Stored, column: Column<'_>) -> Result<(), Error> {
    let text = match stored.is_empty() {
        true => None,
        false => stored.sealed(change.seal()?, column)?,
    };
    let (table, row, name) = column.table();
    let update = Query::update()
        .table(Alias::new(table))
        .value(Alias::new(name), text)
        .and_where(Expr::col(Alias::new("id")).eq(row))
        .take();
    change.connection.execute(&update).await?;
    Ok(())
}

impl Archive {
    /// The passwords and the headers of an action, as this reader may see them. Only
    /// somebody who may change workflows gets the values. Everybody else gets ten
    /// asterisks for each value.
    pub fn action_secrets(&self, reader: &Actor, action: &WorkflowAction) -> ActionSecrets {
        let seal = self.seal().ok().filter(|_| may_change_workflows(reader));
        let headers = action.webhook.as_ref().map(|webhook| {
            let column = Column::Headers {
                webhook: webhook.id,
                url: &webhook.url,
            };
            webhook.headers.shown(seal, column)
        });
        let passwords = Column::Passwords { action: action.id };
        ActionSecrets {
            passwords: action.passwords.shown(seal, passwords),
            headers: headers.unwrap_or_default(),
        }
    }

    /// Seals the passwords and the headers of workflows that a takeover has left in clear
    /// text, because it has no key. A server calls this at its start. A problem is only in
    /// the log, and the next start tries it again.
    pub async fn seal_workflows(&self) {
        match self.try_to_seal_workflows().await {
            Ok(0) => {}
            Ok(count) => tracing::info!(
                "the passwords and headers of {} are encrypted now",
                counted(count, "workflow action")
            ),
            Err(error) => tracing::error!(
                "cannot encrypt the passwords and headers of workflows, and the next start tries \
                 it again: {}",
                reasons(&error)
            ),
        }
    }

    async fn try_to_seal_workflows(&self) -> Result<usize, Error> {
        let seal = self.seal()?;
        let mut connection = self.database().connection().await?;
        let actions = Secrets::read(&mut connection, None).await?;
        drop(connection);
        let is_readable = |action: &Secrets| {
            let mut columns = action.columns();
            columns.all(|(column, stored)| stored.is_readable(seal, column))
        };
        let unreadable = actions.iter().filter(|action| !is_readable(action));
        // The rows follow the actions, and those of two workflows can alternate.
        let unreadable = unreadable.map(|action| (action.workflow_id, action.place()));
        let unreadable = BTreeSet::from_iter(unreadable).into_iter();
        let unreadable: Vec<_> = unreadable.map(|(_, place)| place).collect();
        if !unreadable.is_empty() {
            tracing::warn!(
                "nobody can read the stored passwords or headers of {}, most likely because \
                 PAPERLESS_SECRET_KEY has changed; enter them again: {}",
                counted(unreadable.len(), "workflow"),
                some_of(&unreadable)
            );
        }
        let mut count = 0;
        for action in actions {
            if action.columns().all(|(_, stored)| stored.is_sealed()) {
                continue;
            }
            let id = action.action_id;
            count += usize::from(repeated(|| self.seal_action(seal, id)).await?);
        }
        Ok(count)
    }

    async fn seal_action(&self, seal: &Seal, id: i64) -> Result<bool, Error> {
        let mut transaction = self.database().begin().await?;
        let changed = Self::protect_action(&mut transaction, seal, id).await?;
        transaction.commit().await?;
        Ok(changed)
    }

    pub(crate) async fn seal_restored_workflows(
        &self,
        transaction: &mut Connection,
    ) -> Result<(), Error> {
        for action in Secrets::read(transaction, None).await? {
            if action.columns().any(|(_, stored)| !stored.is_sealed()) {
                Self::protect_action(transaction, self.seal()?, action.action_id).await?;
            }
        }
        Ok(())
    }

    async fn protect_action(
        transaction: &mut Connection,
        seal: &Seal,
        id: i64,
    ) -> Result<bool, Error> {
        let lock = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new(Kind::WorkflowAction.place().table))
            .and_where(Expr::col(Alias::new("id")).eq(id))
            .lock(LockType::Update)
            .take();
        transaction.fetch_all::<(i64,)>(&lock).await?;
        // Somebody can have changed or deleted it in the meantime.
        let action = Secrets::read(transaction, Some(id)).await?;
        let Some(action) = action.into_iter().next() else {
            return Ok(false);
        };
        let mut has_changed = false;
        for (column, stored) in action.columns() {
            if stored.is_sealed() {
                continue;
            }
            let (table, row, name) = column.table();
            let update = Query::update()
                .table(Alias::new(table))
                .value(Alias::new(name), stored.sealed(seal, column)?)
                .and_where(Expr::col(Alias::new("id")).eq(row))
                .take();
            transaction.execute(&update).await?;
            has_changed = true;
        }
        Ok(has_changed)
    }
}
