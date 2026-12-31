use depaper_database::FromRow;
use depaper_database::sea_query::{Alias, Condition, Expr, ExprTrait, Query};

use super::references::name_of;
use crate::object::Change;
use crate::{Error, Kind, escaped};

#[derive(FromRow)]
struct Workflow {
    id: i64,
    name: String,
}

/// Turns off the workflows that have one of these objects in a filter, and
/// takes the objects out of the actions. A workflow without its filter would
/// act on more documents than before. The filter keeps the ID, so nobody can
/// turn the workflow on again by mistake and lose the filter.
pub(crate) async fn before_deletion(
    change: &mut Change<'_>,
    kind: Kind,
    ids: Vec<i64>,
) -> Result<(), Error> {
    let Some(kind_name) = name_of(kind) else {
        return Ok(());
    };
    let connection = &mut *change.connection;
    let system = connection.system();
    let these = || {
        Condition::all()
            .add(Expr::col(Alias::new("object_kind")).eq(kind_name))
            .add(system.id_in_set(Expr::col(Alias::new("object_id")), &ids))
    };
    let triggers = Query::select()
        .column(Alias::new("trigger_id"))
        .from(Alias::new("depaper_workflow_trigger_objects"))
        .cond_where(these())
        .take();
    let workflows = Query::select()
        .column(Alias::new("workflow_id"))
        .from(Alias::new("depaper_workflow_triggers"))
        .and_where(Expr::col(Alias::new("id")).in_subquery(triggers))
        .take();
    let enabled = Query::select()
        .columns(["id", "name"].map(Alias::new))
        .from(Alias::new("depaper_workflows"))
        .and_where(Expr::col(Alias::new("is_enabled")).eq(true))
        .and_where(Expr::col(Alias::new("id")).in_subquery(workflows))
        .take();
    for Workflow { id, name } in connection.fetch_all::<Workflow>(&enabled).await? {
        let disable = Query::update()
            .table(Alias::new("depaper_workflows"))
            .value(Alias::new("is_enabled"), false)
            .value(Alias::new("ai_revision"), uuid::Uuid::new_v4().to_string())
            .and_where(Expr::col(Alias::new("id")).eq(id))
            .take();
        connection.execute(&disable).await?;
        tracing::warn!(
            workflow = id,
            "the workflow {} is turned off now, because {:?} deleted a {} that one of its filters \
             needs",
            escaped(&name),
            change.actor,
            kind.in_words(),
        );
    }
    // Removing an assignment can change the owner or the visible labels
    // of documents sent for suggestions. Invalidate the affected rules.
    let actions = Query::select()
        .column(Alias::new("action_id"))
        .from(Alias::new("depaper_workflow_action_objects"))
        .cond_where(these())
        .take();
    let affected = Query::select()
        .column(Alias::new("workflow_id"))
        .from(Alias::new("depaper_workflow_actions"))
        .and_where(Expr::col(Alias::new("id")).in_subquery(actions))
        .take();
    let revise = Query::update()
        .table(Alias::new("depaper_workflows"))
        .value(Alias::new("ai_revision"), uuid::Uuid::new_v4().to_string())
        .and_where(Expr::col(Alias::new("id")).in_subquery(affected))
        .take();
    connection.execute(&revise).await?;
    let delete = Query::delete()
        .from_table(Alias::new("depaper_workflow_action_objects"))
        .cond_where(these())
        .take();
    connection.execute(&delete).await?;
    Ok(())
}
