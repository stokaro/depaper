//! What a form looks like and which parts of it hold values. Storing the form
//! does not run OCR.
mod checks;
pub(crate) mod choose;
mod preview;
mod reading;
mod run;
mod scan;
mod zones;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_database::{Connection, FromRow};
use depaper_texts::Text;
use serde_json::{Map, Value};

use crate::object::Change;
use crate::{
    Actor, Column, Editable, Error, Kind, Label, LabelInput, MatchAlgorithm, Object, Order,
    Problems, Reading, now,
};

pub(crate) use choose::check_choice;
pub use preview::{OcrPage, OcrSample};
pub use reading::Recognized as OcrValues;
pub(crate) use run::ReadZones;
pub use zones::OcrZone;
pub(crate) use zones::forget_field;

/// A page size, the zones on the page and the rule that selects a document.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct OcrTemplate {
    #[sqlx(flatten)]
    pub label: Label,
    owner_id: Option<i64>,
    pub source_width: i32,
    pub source_height: i32,
    pub sample_document_id: Option<i64>,
    pub is_enabled: bool,
    pub created_at: i64,
    pub modified_at: i64,
    combine_formats: String,
    #[sqlx(skip)]
    pub zones: Vec<OcrZone>,
    #[sqlx(skip)]
    replace_zones: bool,
}

/// An absent field stays as it was. A list of zones always replaces the whole list.
#[derive(Clone, Debug, Default)]
pub struct OcrTemplateInput {
    pub label: LabelInput,
    pub source_width: Option<i32>,
    pub source_height: Option<i32>,
    pub sample_document_id: Option<Option<i64>>,
    pub is_enabled: Option<bool>,
    pub combine_formats: Option<Map<String, Value>>,
    pub zones: Option<Vec<OcrZone>>,
}

impl OcrTemplate {
    pub const BY_NAME: Order<Self> = Order::by("name_sort");

    pub fn formats(&self) -> Map<String, Value> {
        serde_json::from_str(&self.combine_formats).unwrap_or_default()
    }

    /// The common writer has already checked and set the owner under the row lock.
    /// A shared editor can edit zones but cannot start or stop automatic runs.
    async fn accept_owner(
        &self,
        change: &mut Change<'_>,
        id: i64,
        old: Option<&Self>,
    ) -> Result<(), Error> {
        if change.actor.is_superuser() {
            return Ok(());
        }
        let table = || Alias::new(Self::KIND.place().table);
        let here = || Expr::col(Alias::new("id")).eq(id);
        let read = Query::select()
            .column(Alias::new("owner_id"))
            .from(table())
            .and_where(here())
            .take();
        let (owner,): (Option<i64>,) = change.connection.fetch_one(&read).await?;
        if owner.is_none() || owner == change.actor.user_id() {
            return Ok(());
        }
        // A transfer needs the new owner's agreement. On an edit without a
        // transfer the decision that the owner made before still holds.
        let enabled = old.is_some_and(|previous| previous.owner_id == owner && previous.is_enabled);
        if enabled != self.is_enabled {
            let update = Query::update()
                .table(table())
                .value(Alias::new("is_enabled"), enabled)
                .and_where(here())
                .take();
            change.connection.execute(&update).await?;
        }
        Ok(())
    }
}

impl Object for OcrTemplate {
    const KIND: Kind = Kind::OcrTemplate;
    type Details = ();

    fn columns(_: &Actor) -> Vec<Column> {
        Label::COLUMNS
            .into_iter()
            .chain([
                "owner_id",
                "source_width",
                "source_height",
                "sample_document_id",
                "is_enabled",
                "created_at",
                "modified_at",
                "combine_formats",
            ])
            .map(|column| Column::stored(Self::KIND, column))
            .collect()
    }

    fn id(&self) -> i64 {
        self.label.id
    }

    async fn complete(
        connection: &mut Connection,
        _: &Reading<'_, Self>,
        templates: &mut [Self],
    ) -> Result<(), Error> {
        zones::read(connection, templates).await
    }
}

impl Editable for OcrTemplate {
    const TAKEN: (&'static str, Text) = Label::TAKEN;
    type Input = OcrTemplateInput;

    fn changed(old: Option<&Self>, input: Self::Input) -> Result<Self, Problems> {
        let mut problems = Problems::default();
        let mut size = |key, value: Option<i32>| match value {
            Some(n) if n > 0 => n,
            Some(_) => {
                problems.add(
                    key,
                    Text::NumberOutOfRange {
                        first: 1,
                        last: i32::MAX.into(),
                    },
                );
                0
            }
            None => {
                problems.add(key, Text::FieldRequired);
                0
            }
        };
        let source_width = size(
            "source_width",
            input.source_width.or(old.map(|t| t.source_width)),
        );
        let source_height = size(
            "source_height",
            input.source_height.or(old.map(|t| t.source_height)),
        );
        let label = match Label::changed(old.map(|t| &t.label), input.label) {
            Ok(label) => label,
            Err(other) => {
                problems.extend(other);
                return Err(problems);
            }
        };
        if label.match_algorithm() == MatchAlgorithm::Automatic as i32 {
            problems.add("matching_algorithm", Text::NoChoice);
        }
        let modified_at = now();
        let replace_zones = input.zones.is_some();
        let check_formats = replace_zones || input.combine_formats.is_some();
        let result = Self {
            label,
            owner_id: old.and_then(|t| t.owner_id),
            source_width,
            source_height,
            sample_document_id: input
                .sample_document_id
                .unwrap_or_else(|| old.and_then(|t| t.sample_document_id)),
            is_enabled: input
                .is_enabled
                .or(old.map(|t| t.is_enabled))
                .unwrap_or(true),
            created_at: old.map_or(modified_at, |t| t.created_at),
            modified_at,
            combine_formats: input
                .combine_formats
                .map(|mut values| {
                    for value in values.values_mut() {
                        if let Value::Number(number) = value {
                            *value = Value::String(number.to_string());
                        }
                    }
                    Value::Object(values).to_string()
                })
                .unwrap_or_else(|| old.map_or_else(|| "{}".into(), |t| t.combine_formats.clone())),
            zones: input
                .zones
                .unwrap_or_else(|| old.map(|t| t.zones.clone()).unwrap_or_default()),
            replace_zones,
        };
        if replace_zones
            || old
                .is_some_and(|t| (t.source_width, t.source_height) != (source_width, source_height))
        {
            checks::zones(&result, &mut problems);
        }
        if check_formats {
            checks::formats(&result, &mut problems);
        }
        problems.into_result(result)
    }

    fn values(&self) -> Vec<(&'static str, Expr)> {
        let mut values = self.label.values();
        // This resource has ordering by name but no folded name filter.
        values.retain(|(field, _)| *field != "name_fold");
        values.extend([
            ("source_width", self.source_width.into()),
            ("source_height", self.source_height.into()),
            ("sample_document_id", self.sample_document_id.into()),
            ("is_enabled", self.is_enabled.into()),
            ("created_at", self.created_at.into()),
            ("modified_at", self.modified_at.into()),
            ("combine_formats", self.combine_formats.as_str().into()),
        ]);
        values
    }

    async fn hold_documents(
        connection: &mut Connection,
        _: i64,
        change: Option<(&Self, &Self::Input)>,
    ) -> Result<(), Error> {
        // Deleting a custom field locks it before its templates. Use the same order here.
        if let Some(zones) = change.and_then(|(_, input)| input.zones.as_deref()) {
            checks::fields(connection, zones).await?;
        }
        Ok(())
    }

    async fn check(
        connection: &mut Connection,
        actor: &Actor,
        old: Option<&Self>,
        new: Option<&Self>,
    ) -> Result<(), Error> {
        let Some(template) = new else {
            return Ok(());
        };
        checks::stored_size(connection, &template.combine_formats)?;
        let previous = old.and_then(|t| t.sample_document_id);
        let mut problems = actor
            .check_references(
                connection,
                "sample_document",
                Kind::Document,
                previous.as_slice(),
                template.sample_document_id.as_slice(),
            )
            .await?;
        if template.replace_zones {
            checks::references(connection, actor, old, &template.zones, &mut problems).await?;
        }
        problems.into_result(())?;
        Ok(())
    }

    async fn save_parts(
        &self,
        change: &mut Change<'_>,
        id: i64,
        old: Option<&Self>,
    ) -> Result<(), Error> {
        self.accept_owner(change, id, old).await?;
        if self.replace_zones {
            zones::replace(change.connection, id, &self.zones).await?;
        }
        Ok(())
    }
}
