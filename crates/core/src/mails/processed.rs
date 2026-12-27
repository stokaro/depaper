//! What happened to each mail. Such a record also makes the next fetch leave the
//! mail out, so a user who deletes it gets the mail again.

use depaper_database::sea_query::{Alias, Condition, Expr, ExprTrait, Query};
use depaper_database::{Connection, FromRow, System};
use depaper_texts::Text;

use super::row::MailEnd;
use crate::access::not_allowed;
use crate::object::repeated;
use crate::{
    Access, Action, Actor, Archive, Column, Error, Filter, Kind, Object, Order, Problems, Right,
};

/// The record of a mail. Only the server writes one.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct ProcessedMail {
    pub id: i64,
    pub rule_id: i64,
    pub folder: String,
    /// The number of the mail on its server.
    pub uid: String,
    pub subject: String,
    /// The time in the mail, in microseconds since 1970.
    pub received_at: i64,
    pub processed_at: i64,
    /// One of [`ProcessedMail::STATUS`].
    pub status: String,
    /// Why there is no success, or what a user has to know in spite of it.
    pub error: Option<String>,
    /// The owner of the rule at that time.
    pub owner_id: Option<i64>,
}

impl ProcessedMail {
    pub const BY_ID: Order<Self> = Order::by("id");
    pub const BY_PROCESSED: Order<Self> = Order::by("processed_at");
    pub const BY_RECEIVED: Order<Self> = Order::by("received_at");
    pub const BY_STATUS: Order<Self> = Order::by("status");

    pub const STATUS: [&'static str; 3] = [
        MailEnd::Success.name(),
        MailEnd::Failed.name(),
        MailEnd::Nothing.name(),
    ];

    /// Another text than one of [`ProcessedMail::STATUS`] finds nothing.
    pub fn with_status(status: &str) -> Filter<Self> {
        let known = Self::STATUS.into_iter().find(|known| *known == status);
        Filter::new(move |_, _| {
            let status = Self::KIND.column("status").eq(known.unwrap_or_default());
            Condition::all().add(status)
        })
    }

    /// The records of one rule. It is a problem of the field `rule` if there is no such
    /// rule. The reader gets the same for a rule that they cannot see, if they also do
    /// not see a record of it.
    pub fn of_rule(rule: i64) -> Filter<Self> {
        Filter::reading(move |reader, connection| {
            Box::pin(async move {
                let of_rule = Self::KIND.column("rule_id").eq(rule);
                let seen = reader
                    .visible(Self::KIND)
                    .expr(Expr::val(1))
                    .and_where(of_rule.clone())
                    .limit(1)
                    .take();
                let is_known = connection.fetch_optional::<(i32,)>(&seen).await?.is_some()
                    || reader
                        .unknown(connection, Kind::MailRule, [rule].into())
                        .await?
                        .is_empty();
                match is_known {
                    true => Ok(Condition::all().add(of_rule)),
                    false => Err(Problems::one("rule", Text::NoChoice).into()),
                }
            })
        })
    }
}

impl Object for ProcessedMail {
    const KIND: Kind = Kind::ProcessedMail;
    type Details = ();

    fn columns(_: &Actor) -> Vec<Column> {
        [
            "id",
            "rule_id",
            "folder",
            "uid",
            "subject",
            "received_at",
            "processed_at",
            "status",
            "error",
            "owner_id",
        ]
        .map(|name| Column::stored(Self::KIND, name))
        .into()
    }

    fn id(&self) -> i64 {
        self.id
    }
}

impl Archive {
    /// Deletes records, so that the next fetch takes their mails again. One record that
    /// the actor may not delete refuses all of them. A number without a record does not
    /// matter.
    pub async fn forget_mails(&self, actor: &Actor, ids: &[i64]) -> Result<(), Error> {
        let kind = Kind::ProcessedMail;
        actor.require(Right::To(Action::Delete, kind))?;
        repeated(async || {
            let mut transaction = self.database().begin().await?;
            forget(&mut transaction, actor, ids).await?;
            Ok(transaction.commit().await?)
        })
        .await
    }
}

async fn forget(connection: &mut Connection, actor: &Actor, ids: &[i64]) -> Result<(), Error> {
    let kind = Kind::ProcessedMail;
    let table = || Alias::new(kind.place().table);
    let chosen = |system: System| system.id_in_set(kind.column("id"), ids);
    let system = connection.system();
    let foreign = Query::select()
        .expr(Expr::val(1))
        .from(table())
        .and_where(chosen(system))
        .cond_where(actor.condition(Access::Delete, kind).not())
        .limit(1)
        .take();
    if connection
        .fetch_optional::<(i32,)>(&foreign)
        .await?
        .is_some()
    {
        return Err(not_allowed());
    }
    let delete = Query::delete()
        .from_table(table())
        .and_where(chosen(system))
        .take();
    connection.execute(&delete).await?;
    Ok(())
}
