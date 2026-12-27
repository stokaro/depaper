//! How much the archive has, for the dashboard and for programs that watch it.

use std::time::Duration;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Func, Order, Query, SelectStatement};
use depaper_database::{Connection, System};
use tokio::time::sleep;

use crate::access::column;
use crate::object::repeated;
use crate::{Actor, Archive, Error, Kind, Right};

const FILES: &str = "depaper_document_files";
const TAGS: &str = "depaper_document_tags";
const TEXTS: &str = "depaper_document_texts";
/// The length of the text of a file. Without a value, nobody has counted it yet.
const COUNT: &str = "character_count";

/// How many texts the server counts with one statement. Nobody else can write to
/// SQLite in this time.
const PORTION: u64 = 200;

/// The time for others between two portions.
const PAUSE: Duration = Duration::from_millis(50);

const PAUSE_AFTER_ERROR: Duration = Duration::from_mins(1);

/// Everything here counts only what the reader sees, except with the right
/// `ViewGlobalStatistics`. Documents in the trash and older versions of a
/// document do not count.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Statistics {
    pub documents: u64,
    /// Nothing if no tag is an inbox tag.
    pub inbox: Option<Inbox>,
    /// The type of the first file of each document, the largest number first.
    pub file_types: Vec<(String, u64)>,
    pub characters: Characters,
    pub tags: u64,
    pub correspondents: u64,
    pub document_types: u64,
    pub storage_paths: u64,
    pub highest_serial_number: Option<i64>,
}

/// The length of the newest text of each document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Characters {
    pub count: u64,
    /// After an update of the server, the texts of an older version are counted
    /// while the server runs. Until then, `count` has only some of them.
    pub is_complete: bool,
}

/// The documents that nobody has looked at yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inbox {
    /// The documents with at least one of the tags.
    pub documents: u64,
    /// In the order of their IDs, and never empty.
    pub tags: Vec<i64>,
}

impl Archive {
    /// The database gives up after the limit, and the error is `TooSlow`.
    pub async fn statistics(&self, actor: &Actor, limit: Duration) -> Result<Statistics, Error> {
        let actor = actor.clone();
        self.read_within(limit, false, |mut connection| async move {
            Counting {
                connection: &mut connection,
                sees_all: actor.may(Right::ViewGlobalStatistics),
                actor: &actor,
            }
            .statistics()
            .await
        })
        .await
    }

    /// Counts the characters of the texts from before an update of the server. That can
    /// take minutes, so it goes on beside all other work, and after a stop the next
    /// start continues. The search does not read this column, so its index stays as it
    /// is.
    pub async fn count_characters(&self) {
        let (mut files, mut last) = (0, i64::MIN);
        loop {
            match repeated(|| self.count_portion(last)).await {
                Ok(None) => break,
                Ok(Some((number, highest))) => {
                    files += number;
                    last = highest;
                    sleep(PAUSE).await;
                }
                Err(error) => {
                    tracing::warn!("cannot count the characters of older texts: {error}");
                    sleep(PAUSE_AFTER_ERROR).await;
                }
            }
        }
        if files > 0 {
            tracing::info!(files, "the texts of an older version have their length now");
        }
    }

    /// Counts the next texts after this file. The answer has their number and the last
    /// file, or nothing at the end.
    async fn count_portion(&self, last: i64) -> Result<Option<(usize, i64)>, Error> {
        let id = || Expr::col(Alias::new("id"));
        let open = Query::select()
            .expr(id())
            .from(Alias::new(FILES))
            .and_where(Expr::col(Alias::new(COUNT)).is_null())
            // Without this, PostgreSQL passes the old forms of all rows that have their
            // length already, again for each portion.
            .and_where(id().gt(last))
            .order_by(Alias::new("id"), Order::Asc)
            .limit(PORTION)
            .take();
        let open: Vec<(i64,)> = self.database().connection().await?.fetch_all(&open).await?;
        let Some((highest,)) = open.last() else {
            return Ok(None);
        };
        let length = Query::select()
            .expr(Func::char_length(column(TEXTS, "content")))
            .from(Alias::new(TEXTS))
            .and_where(column(TEXTS, "file_id").eq(column(FILES, "id")))
            .take();
        // Whoever writes a text in the meantime writes its length too, and that one stays.
        let count = Query::update()
            .table(Alias::new(FILES))
            .value(
                Alias::new(COUNT),
                Func::coalesce([Expr::expr(length), Expr::val(0)]),
            )
            .and_where(id().is_in(open.iter().map(|(id,)| *id)))
            .and_where(Expr::col(Alias::new(COUNT)).is_null())
            .take();
        self.database().writer().await?.execute(&count).await?;
        Ok(Some((open.len(), *highest)))
    }
}

struct Counting<'a> {
    connection: &'a mut Connection,
    actor: &'a Actor,
    sees_all: bool,
}

impl Counting<'_> {
    /// The rows that count, without any columns yet.
    fn rows(&self, kind: Kind) -> SelectStatement {
        match self.sees_all {
            true => Query::select()
                .from(Alias::new(kind.place().table))
                .cond_where(kind.exists())
                .take(),
            false => self.actor.visible(kind),
        }
    }

    async fn statistics(mut self) -> Result<Statistics, Error> {
        let highest = self
            .rows(Kind::Document)
            .expr(Func::max(Kind::Document.column("archive_serial_number")))
            .take();
        let (highest_serial_number,) = self.connection.fetch_one(&highest).await?;
        Ok(Statistics {
            documents: self.count(Kind::Document).await?,
            inbox: self.inbox().await?,
            file_types: self.file_types().await?,
            characters: self.characters().await?,
            tags: self.count(Kind::Tag).await?,
            correspondents: self.count(Kind::Correspondent).await?,
            document_types: self.count(Kind::DocumentType).await?,
            storage_paths: self.count(Kind::StoragePath).await?,
            highest_serial_number,
        })
    }

    async fn count(&mut self, kind: Kind) -> Result<u64, Error> {
        let rows = self.rows(kind);
        self.number(rows).await
    }

    async fn number(&mut self, mut rows: SelectStatement) -> Result<u64, Error> {
        let count = rows.expr(Expr::cust("COUNT(*)")).take();
        let (count,): (i64,) = self.connection.fetch_one(&count).await?;
        Ok(count.unsigned_abs())
    }

    /// The same documents as in the list with `is_in_inbox`.
    async fn inbox(&mut self) -> Result<Option<Inbox>, Error> {
        let tags = self
            .rows(Kind::Tag)
            .expr(Kind::Tag.column("id"))
            .and_where(Kind::Tag.column("is_inbox_tag").eq(true))
            .order_by_expr(Kind::Tag.column("id"), Order::Asc)
            .take();
        let tags: Vec<(i64,)> = self.connection.fetch_all(&tags).await?;
        let tags: Vec<_> = tags.into_iter().map(|(id,)| id).collect();
        if tags.is_empty() {
            return Ok(None);
        }
        let is_inbox = column(TAGS, "tag_id");
        let is_inbox = self.connection.system().id_in_set(is_inbox, &tags);
        let waiting = Query::select()
            .expr(column(TAGS, "document_id"))
            .from(Alias::new(TAGS))
            .and_where(is_inbox)
            .take();
        let documents = self
            .rows(Kind::Document)
            .and_where(Kind::Document.column("id").in_subquery(waiting))
            .take();
        Ok(Some(Inbox {
            documents: self.number(documents).await?,
            tags,
        }))
    }

    /// The first file has the ID of the document. The filter `mime_type` of the
    /// list looks at the same file, so a client can lead from a type to its
    /// documents.
    async fn file_types(&mut self) -> Result<Vec<(String, u64)>, Error> {
        let mime_type = column(FILES, "mime_type");
        let first = column(FILES, "id").eq(Kind::Document.column("id"));
        let types = self
            .rows(Kind::Document)
            .inner_join(Alias::new(FILES), first)
            .expr_as(mime_type.clone(), Alias::new("mime_type"))
            .expr_as(Expr::cust("COUNT(*)"), Alias::new("count"))
            .add_group_by([mime_type])
            .take();
        let types: Vec<(String, i64)> = self.connection.fetch_all(&types).await?;
        let mut types: Vec<_> = types
            .into_iter()
            .map(|(name, count)| (name, count.unsigned_abs()))
            .collect();
        // Types with the same number always have the same order.
        types.sort_by(|(one, first), (other, second)| second.cmp(first).then(one.cmp(other)));
        Ok(types)
    }

    async fn characters(&mut self) -> Result<Characters, Error> {
        let newest = column(FILES, "id").eq(Kind::Document.column("current_file_id"));
        let known = || column(FILES, COUNT);
        let whole = match self.connection.system() {
            System::MariaDb => "SIGNED",
            System::Sqlite | System::Postgres => "BIGINT",
        };
        let sum = Expr::expr(Func::coalesce([known().sum(), Expr::val(0)]));
        let numbers = self
            .rows(Kind::Document)
            .inner_join(Alias::new(FILES), newest)
            .expr(sum.cast_as(Alias::new(whole)))
            .expr(Expr::cust("COUNT(*)"))
            .expr(known().count())
            .take();
        let (sum, all, counted): (i64, i64, i64) = self.connection.fetch_one(&numbers).await?;
        Ok(Characters {
            count: sum.unsigned_abs(),
            is_complete: all == counted,
        })
    }
}
