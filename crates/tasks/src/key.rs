use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_database::{Connection, Error};
use sqlx::FromRow;

use crate::Added;

const TABLE: &str = "depaper_upload_keys";

/// What a client sends with a file, so that the same file is not added twice
/// when the client sends it again. Each user has their own keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    pub user: i64,
    pub text: String,
}

/// The file that came first with a key.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Known {
    /// The SHA-256 of the file.
    pub checksum: String,
    /// The random number of the newest attempt of its import.
    pub task_id: String,
}

impl Key {
    pub async fn find(&self, connection: &mut Connection) -> Result<Option<Known>, Error> {
        let (key, task) = (Alias::new(TABLE), Alias::new(crate::task::TABLE));
        let is_task = Expr::col((task.clone(), Alias::new("id")))
            .equals((key.clone(), Alias::new("task_id")));
        let find = Query::select()
            .column((key.clone(), Alias::new("checksum")))
            .column((task.clone(), Alias::new("task_id")))
            .from(key.clone())
            .inner_join(task, is_task)
            .and_where(Expr::col((key.clone(), Alias::new("user_id"))).eq(self.user))
            .and_where(Expr::col((key, Alias::new("idempotency_key"))).eq(self.text.as_str()))
            .take();
        connection.fetch_optional(&find).await
    }

    /// Belongs into the transaction that adds the task. It fails when another
    /// request was faster, and then the transaction must not be committed.
    pub async fn store(
        &self,
        connection: &mut Connection,
        checksum: &str,
        task: &Added,
    ) -> Result<(), Error> {
        let store = Query::insert()
            .into_table(Alias::new(TABLE))
            .columns(["user_id", "idempotency_key", "checksum", "task_id"].map(Alias::new))
            .values_panic([
                self.user.into(),
                self.text.as_str().into(),
                checksum.into(),
                task.id.into(),
            ])
            .take();
        connection.execute(&store).await.map(|_| ())
    }
}

/// Lets the key of a task lead to the one that does the same work again.
pub(crate) async fn move_to(
    connection: &mut Connection,
    task: i64,
    next: &Added,
) -> Result<(), Error> {
    let change = Query::update()
        .table(Alias::new(TABLE))
        .value(Alias::new("task_id"), next.id)
        .and_where(Expr::col(Alias::new("task_id")).eq(task))
        .take();
    connection.execute(&change).await.map(|_| ())
}
