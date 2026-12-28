//! A zone refers to its own page size or to that of the whole template.
use std::collections::BTreeMap;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, LockType, Order, Query};
use depaper_database::{Connection, FromRow};
use depaper_texts::Text;
use serde_json::{Map, Value};

use super::OcrTemplate;
use crate::{Error, Kind, Problems, now};

const ZONES: &str = "depaper_ocr_zones";
const COLUMNS: [&str; 16] = [
    "template_id",
    "name",
    "target",
    "custom_field_id",
    "page",
    "x",
    "y",
    "width",
    "height",
    "source_width",
    "source_height",
    "ocr_language",
    "transform",
    "date_format",
    "validation_regex",
    "position",
];

/// One rectangle in the coordinates of the source page. New zones get their ID
/// from the database, even if a client sends an old ID.
#[derive(Clone, Debug, Default, PartialEq, Eq, FromRow)]
pub struct OcrZone {
    pub id: i64,
    pub name: String,
    pub target: String,
    pub custom_field_id: Option<i64>,
    pub page: Option<i32>,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub source_width: Option<i32>,
    pub source_height: Option<i32>,
    pub ocr_language: String,
    pub transform: String,
    pub date_format: String,
    pub validation_regex: String,
    pub position: i32,
}

#[derive(FromRow)]
struct Stored {
    template_id: i64,
    #[sqlx(flatten)]
    zone: OcrZone,
}

pub(super) async fn read(
    connection: &mut Connection,
    templates: &mut [OcrTemplate],
) -> Result<(), Error> {
    if templates.is_empty() {
        return Ok(());
    }
    let ids: Vec<_> = templates.iter().map(|t| t.label.id).collect();
    let mut by_id: BTreeMap<_, _> = templates.iter_mut().map(|t| (t.label.id, t)).collect();
    let template = Expr::col(Alias::new("template_id"));
    let query = Query::select()
        .column(Alias::new("id"))
        .columns(COLUMNS.map(Alias::new))
        .from(Alias::new(ZONES))
        .and_where(connection.system().id_in_set(template, &ids))
        .order_by(Alias::new("position"), Order::Asc)
        .order_by(Alias::new("id"), Order::Asc)
        .take();
    for row in connection.fetch_all::<Stored>(&query).await? {
        if let Some(template) = by_id.get_mut(&row.template_id) {
            template.zones.push(row.zone);
        }
    }
    Ok(())
}

pub(super) async fn replace(
    connection: &mut Connection,
    id: i64,
    zones: &[OcrZone],
) -> Result<(), Error> {
    let remove = Query::delete()
        .from_table(Alias::new(ZONES))
        .and_where(Expr::col(Alias::new("template_id")).eq(id))
        .take();
    connection.execute(&remove).await?;
    // The limit on the number of parameters concerns all rows of one statement.
    for batch in zones.chunks(50) {
        let mut insert = Query::insert()
            .into_table(Alias::new(ZONES))
            .columns(COLUMNS.map(Alias::new))
            .take();
        for z in batch {
            insert.values_panic([
                id.into(),
                z.name.as_str().into(),
                z.target.as_str().into(),
                z.custom_field_id.into(),
                z.page.into(),
                z.x.into(),
                z.y.into(),
                z.width.into(),
                z.height.into(),
                z.source_width.into(),
                z.source_height.into(),
                z.ocr_language.as_str().into(),
                z.transform.as_str().into(),
                z.date_format.as_str().into(),
                z.validation_regex.as_str().into(),
                z.position.into(),
            ]);
        }
        connection.execute(&insert).await?;
    }
    Ok(())
}

/// The foreign key clears the field of a zone. Remove only its entry in the
/// formats, in the same transaction, before that key is gone.
pub(crate) async fn forget_field(connection: &mut Connection, field: i64) -> Result<(), Error> {
    let templates = || Alias::new(Kind::OcrTemplate.place().table);
    let used = Query::select()
        .column(Alias::new("template_id"))
        .from(Alias::new(ZONES))
        .and_where(Expr::col(Alias::new("custom_field_id")).eq(field))
        .take();
    let read = Query::select()
        .columns(["id", "combine_formats"].map(Alias::new))
        .from(templates())
        .and_where(Expr::col(Alias::new("id")).in_subquery(used))
        .order_by(Alias::new("id"), Order::Asc)
        .lock(LockType::Update)
        .take();
    let key = field.to_string();
    for (id, stored) in connection.fetch_all::<(i64, String)>(&read).await? {
        let mut formats: Map<String, Value> = serde_json::from_str(&stored)
            .map_err(|_| Problems::one("combine_formats", Text::NoJson))?;
        formats.remove(&key);
        let encoded = Value::Object(formats).to_string();
        super::checks::stored_size(connection, &encoded)?;
        let write = Query::update()
            .table(templates())
            .value(Alias::new("combine_formats"), encoded)
            .value(Alias::new("modified_at"), now())
            .and_where(Expr::col(Alias::new("id")).eq(id))
            .take();
        connection.execute(&write).await?;
    }
    Ok(())
}
