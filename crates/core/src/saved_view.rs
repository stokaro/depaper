//! Saved views: filters of the document list with a name. The server keeps them
//! and does not run them. A client reads a view and asks for the documents.

use std::collections::{BTreeMap, BTreeSet};

use depaper_database::sea_query::{Alias, Expr, ExprTrait, LockType, Order as Direction, Query};
use depaper_database::{Connection, FromRow, folded, sort_key};
use depaper_texts::Text;
use serde_json::Value;

use crate::object::{Change, taken};
use crate::preferences::{self, Shelf, ShownViews};
use crate::{Actor, Column, Editable, Error, Kind, Object, Order, Problems, Reading, workflow};

const RULES: &str = "depaper_saved_view_rules";

/// The columns of the document list that a view can show, without the custom
/// fields.
const COLUMNS: [&str; 12] = [
    "title",
    "created",
    "added",
    "tag",
    "correspondent",
    "documenttype",
    "storagepath",
    "note",
    "owner",
    "shared",
    "asn",
    "pagecount",
];

/// The rest of the name is the ID of the custom field.
const FIELD_COLUMN: &str = "custom_field_";

/// The order that a view gets when its custom field is deleted.
const USUAL_ORDER: &str = "created";

/// So many rules go to the database at once. SQLite has a limit for the values
/// of one statement.
const RULES_AT_ONCE: usize = 1000;

/// A filter of the document list with a name, an order and a form.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct SavedView {
    pub id: i64,
    pub name: String,
    /// An old installation can have several views with one name and one owner.
    /// They have different numbers here. All others have 0.
    name_copy: i32,
    owner_id: Option<i64>,
    pub icon: String,
    pub sort_field: Option<String>,
    pub sort_reverse: bool,
    pub page_size: Option<i32>,
    pub display_mode: Option<String>,
    display_fields: Option<String>,
    #[sqlx(skip)]
    pub rules: Vec<FilterRule>,
    /// Whether the reader has the view on the dashboard. Each user decides that
    /// alone.
    #[sqlx(skip)]
    pub is_on_dashboard: bool,
    #[sqlx(skip)]
    pub is_in_sidebar: bool,
}

/// One condition of a view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterRule {
    /// The position in [`SavedView::RULE_PARAMETERS`].
    pub rule_type: i32,
    pub value: Option<String>,
}

/// A change of a view. A field with `None` keeps its value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SavedViewInput {
    pub name: Option<String>,
    pub icon: Option<&'static str>,
    pub sort_field: Option<Option<String>>,
    pub sort_reverse: Option<bool>,
    pub page_size: Option<Option<i32>>,
    pub display_mode: Option<Option<&'static str>>,
    pub display_fields: Option<Vec<String>>,
    /// All rules of the view. They take the place of the old ones.
    pub rules: Option<Vec<FilterRule>>,
    /// Whether the actor wants the view on the own dashboard.
    pub is_on_dashboard: Option<bool>,
    pub is_in_sidebar: Option<bool>,
}

impl SavedView {
    pub const BY_NAME: Order<Self> = Order::by("name_sort");

    pub const LONGEST_NAME: usize = 128;
    pub const LONGEST_SORT_FIELD: usize = 128;
    pub const LONGEST_VALUE: usize = 255;

    /// A client can name a column twice. MariaDB has a limit for the text with
    /// all names.
    pub const MOST_COLUMNS: usize = 1000;

    pub const DEFAULT_ICON: &'static str = "funnel";

    pub const DISPLAY_MODES: [&'static str; 3] = ["table", "smallCards", "largeCards"];

    /// The names are a part of the contract.
    pub const ICONS: [&'static str; 57] = [
        "archive",
        "bank",
        "basket",
        "bell",
        "bookmark",
        "boxes",
        "briefcase",
        "building",
        "calculator",
        "calendar",
        "camera",
        "card-checklist",
        "cash",
        "chat-left-text",
        "check-circle",
        "clipboard",
        "clock-history",
        "credit-card",
        "download",
        "envelope",
        "exclamation-triangle",
        "file-earmark",
        "file-earmark-check",
        "file-earmark-lock",
        "file-earmark-medical",
        "file-earmark-person",
        "file-earmark-spreadsheet",
        "file-text",
        "files",
        "folder",
        "funnel",
        "gear",
        "globe2",
        "hash",
        "heart",
        "house",
        "inbox",
        "journals",
        "list-task",
        "newspaper",
        "paperclip",
        "people",
        "person",
        "printer",
        "receipt",
        "safe",
        "search",
        "send",
        "shop",
        "stack",
        "stars",
        "tag",
        "tags",
        "telephone",
        "truck",
        "upc-scan",
        "wallet2",
    ];

    /// For each type of a rule, the parameter of the document list that gets the
    /// value. The number of the type is the position here. Types 0 and 19 come
    /// from older clients and mean the same as 48 and 49. Without a value, the
    /// types 3, 4 and 25 stand for `correspondent__isnull` and so on.
    pub const RULE_PARAMETERS: [&'static str; 51] = [
        "title_search",
        "content__icontains",
        "archive_serial_number",
        "correspondent__id",
        "document_type__id",
        "is_in_inbox",
        "tags__id__all",
        "is_tagged",
        "created__date__lt",
        "created__date__gt",
        "created__year",
        "created__month",
        "created__day",
        "added__date__lt",
        "added__date__gt",
        "modified__date__lt",
        "modified__date__gt",
        "tags__id__none",
        "archive_serial_number__isnull",
        "text",
        "query",
        "more_like_id",
        "tags__id__in",
        "archive_serial_number__gt",
        "archive_serial_number__lt",
        "storage_path__id",
        "correspondent__id__in",
        "correspondent__id__none",
        "document_type__id__in",
        "document_type__id__none",
        "storage_path__id__in",
        "storage_path__id__none",
        "owner__id",
        "owner__id__in",
        "owner__isnull",
        "owner__id__none",
        "custom_fields__icontains",
        "shared_by__id",
        "custom_fields__id__all",
        "custom_fields__id__in",
        "custom_fields__id__none",
        "has_custom_fields",
        "custom_field_query",
        "created__date__lte",
        "created__date__gte",
        "added__date__lte",
        "added__date__gte",
        "mime_type",
        "title_search",
        "text",
        "has_duplicates",
    ];

    /// The columns of the list, or nothing if the client uses its own ones.
    pub fn display_fields(&self) -> Option<Vec<String>> {
        let fields = self.display_fields.as_deref()?;
        serde_json::from_str(fields).ok()
    }

    /// The columns that the old view does not have.
    fn new_columns<'a>(&self, old: Option<&'a Self>) -> impl Iterator<Item = String> + use<'a> {
        let old = old.and_then(Self::display_fields).unwrap_or_default();
        let new = self.display_fields().unwrap_or_default().into_iter();
        new.filter(move |column| !old.contains(column))
    }
}

/// The ID in the name of a column for a custom field.
fn field_of(column: &str) -> Option<i64> {
    let id = column.strip_prefix(FIELD_COLUMN)?.parse().ok()?;
    // There is only one name for each field.
    (column == field_column(id)).then_some(id)
}

fn field_column(field: i64) -> String {
    format!("{FIELD_COLUMN}{field}")
}

impl Object for SavedView {
    const KIND: Kind = Kind::SavedView;
    type Details = ();

    fn columns(_: &Actor) -> Vec<Column> {
        [
            "id",
            "name",
            "name_copy",
            "owner_id",
            "icon",
            "sort_field",
            "sort_reverse",
            "page_size",
            "display_mode",
            "display_fields",
        ]
        .map(|name| Column::stored(Self::KIND, name))
        .into()
    }

    fn id(&self) -> i64 {
        self.id
    }

    async fn complete(
        connection: &mut Connection,
        reading: &Reading<'_, Self>,
        views: &mut [Self],
    ) -> Result<(), Error> {
        if views.is_empty() {
            return Ok(());
        }
        let ids: Vec<_> = views.iter().map(|view| view.id).collect();
        let view = Expr::col(Alias::new("saved_view_id"));
        let of_these = connection.system().id_in_set(view, &ids);
        let rules = Query::select()
            .columns(["saved_view_id", "rule_type", "value"].map(Alias::new))
            .from(Alias::new(RULES))
            .and_where(of_these)
            .order_by(Alias::new("saved_view_id"), Direction::Asc)
            .order_by(Alias::new("position"), Direction::Asc)
            .take();
        let mut of_views: BTreeMap<i64, Vec<FilterRule>> = BTreeMap::new();
        let rules: Vec<(i64, i32, Option<String>)> = connection.fetch_all(&rules).await?;
        for (view, rule_type, value) in rules {
            let rule = FilterRule { rule_type, value };
            of_views.entry(view).or_default().push(rule);
        }
        let shown = match reading.actor.user_id() {
            Some(user) => ShownViews::read(connection, user).await?,
            None => ShownViews::default(),
        };
        for view in views {
            view.rules = of_views.remove(&view.id).unwrap_or_default();
            view.is_on_dashboard = shown.dashboard.contains(&view.id);
            view.is_in_sidebar = shown.sidebar.contains(&view.id);
        }
        Ok(())
    }
}

impl Editable for SavedView {
    const TAKEN: (&'static str, Text) = ("error", Text::NameTaken);
    type Input = SavedViewInput;

    fn changed(old: Option<&Self>, input: SavedViewInput) -> Result<Self, Problems> {
        let mut problems = Problems::default();
        let name = input.name.or(old.map(|old| old.name.clone()));
        if name.is_none() {
            problems.add("name", Text::FieldRequired);
        }
        let rules = input.rules.or(old.map(|old| old.rules.clone()));
        if rules.is_none() {
            problems.add("filter_rules", Text::FieldRequired);
        }
        let columns = input.display_fields.as_ref();
        if columns.is_some_and(|columns| columns.len() > Self::MOST_COLUMNS) {
            let most = Self::MOST_COLUMNS;
            problems.add("display_fields", Text::TooManyColumns { most });
            return Err(problems);
        }
        let old_text = |value: fn(&Self) -> &Option<String>| old.and_then(|old| value(old).clone());
        let view = Self {
            id: old.map_or(0, |old| old.id),
            name_copy: match old {
                Some(old) if name.as_ref() == Some(&old.name) => old.name_copy,
                _ => 0,
            },
            name: name.unwrap_or_default(),
            owner_id: old.and_then(|old| old.owner_id),
            icon: match (input.icon, old) {
                (Some(icon), _) => icon.into(),
                (None, Some(old)) => old.icon.clone(),
                (None, None) => Self::DEFAULT_ICON.into(),
            },
            sort_field: input
                .sort_field
                .unwrap_or_else(|| old_text(|old| &old.sort_field)),
            sort_reverse: input
                .sort_reverse
                .unwrap_or_else(|| old.is_some_and(|old| old.sort_reverse)),
            page_size: input
                .page_size
                .unwrap_or_else(|| old.and_then(|old| old.page_size)),
            display_mode: match input.display_mode {
                Some(mode) => mode.map(Into::into),
                None => old_text(|old| &old.display_mode),
            },
            display_fields: match input.display_fields {
                // Without any column, the client uses its own ones.
                Some(columns) if columns.is_empty() => None,
                Some(columns) => Some(Value::from(columns).to_string()),
                None => old_text(|old| &old.display_fields),
            },
            rules: rules.unwrap_or_default(),
            is_on_dashboard: input
                .is_on_dashboard
                .unwrap_or_else(|| old.is_some_and(|old| old.is_on_dashboard)),
            is_in_sidebar: input
                .is_in_sidebar
                .unwrap_or_else(|| old.is_some_and(|old| old.is_in_sidebar)),
        };
        for column in view.new_columns(old) {
            if !COLUMNS.contains(&column.as_str()) && field_of(&column).is_none() {
                problems.add(Problems::WHOLE, Text::MissingColumn { column });
            }
        }
        problems.into_result(view)
    }

    fn values(&self) -> Vec<(&'static str, Expr)> {
        vec![
            ("name", self.name.as_str().into()),
            ("name_sort", sort_key(&self.name).into()),
            ("name_fold", folded(&self.name).into()),
            ("name_copy", self.name_copy.into()),
            ("icon", self.icon.as_str().into()),
            ("sort_field", self.sort_field.as_deref().into()),
            ("sort_reverse", self.sort_reverse.into()),
            ("page_size", self.page_size.into()),
            ("display_mode", self.display_mode.as_deref().into()),
            ("display_fields", self.display_fields.as_deref().into()),
        ]
    }

    /// Holds the custom fields that the view shall get. The deletion of a field
    /// holds the field first and then the views, so a change of a view does it
    /// in the same order.
    async fn hold_documents(
        connection: &mut Connection,
        _: i64,
        change: Option<(&Self, &SavedViewInput)>,
    ) -> Result<(), Error> {
        let Some((_, input)) = change else {
            return Ok(());
        };
        let columns = input.display_fields.iter().flatten();
        let order = input.sort_field.iter().flatten();
        let fields = columns.chain(order).filter_map(|name| field_of(name));
        hold_fields(connection, fields.collect()).await
    }

    /// A custom field that the actor cannot see is an error like a missing one.
    /// A column that the view has already stays allowed.
    async fn check(
        connection: &mut Connection,
        actor: &Actor,
        old: Option<&Self>,
        new: Option<&Self>,
    ) -> Result<(), Error> {
        let Some(new) = new else {
            return Ok(());
        };
        let fields: Vec<_> = new
            .new_columns(old)
            .filter_map(|column| field_of(&column))
            .collect();
        if old.is_none() {
            let order = new.sort_field.as_deref().and_then(field_of);
            let fields = fields.iter().copied().chain(order);
            hold_fields(connection, fields.collect()).await?;
        }
        let kind = Kind::CustomField;
        let missing = actor.check_references(connection, Problems::WHOLE, kind, &[], &fields);
        Ok(missing.await?.into_result(())?)
    }

    async fn save_parts(
        &self,
        change: &mut Change<'_>,
        id: i64,
        old: Option<&Self>,
    ) -> Result<(), Error> {
        self.keep_name_unique(change.connection, id, old).await?;
        if old.is_none_or(|old| old.rules != self.rules) {
            write_rules(change.connection, id, &self.rules).await?;
        }
        let Some(user) = change.actor.user_id() else {
            return Ok(());
        };
        let is_new = |now: bool, before: fn(&Self) -> bool| now != old.is_some_and(before);
        let mut shelves = Vec::new();
        if is_new(self.is_on_dashboard, |old| old.is_on_dashboard) {
            shelves.push((Shelf::Dashboard, self.is_on_dashboard));
        }
        if is_new(self.is_in_sidebar, |old| old.is_in_sidebar) {
            shelves.push((Shelf::Sidebar, self.is_in_sidebar));
        }
        preferences::show_view(change.connection, user, id, &shelves).await
    }

    async fn before_deletion(&self, change: &mut Change<'_>) -> Result<(), Error> {
        preferences::forget_view(change.connection, self.id).await?;
        workflow::before_deletion(change, Self::KIND, vec![self.id]).await
    }
}

impl SavedView {
    /// The index of the database allows a view with the name of an old copy,
    /// because the numbers of the two are different. So a view that gets a name
    /// or an owner looks for the others itself, and has the number 0 then. Of
    /// two such views at the same moment, the index refuses the second one.
    async fn keep_name_unique(
        &self,
        connection: &mut Connection,
        id: i64,
        old: Option<&Self>,
    ) -> Result<(), Error> {
        let table = || Alias::new(Self::KIND.place().table);
        let of_view = || Expr::col(Alias::new("id")).eq(id);
        let owner = Query::select()
            .column(Alias::new("owner_id"))
            .from(table())
            .and_where(of_view())
            .take();
        let (owner,): (Option<i64>,) = connection.fetch_one(&owner).await?;
        if old.is_some_and(|old| old.name == self.name && old.owner_id == owner) {
            return Ok(());
        }
        let other = Query::select()
            .column(Alias::new("id"))
            .from(table())
            .and_where(Expr::col(Alias::new("name")).eq(self.name.as_str()))
            .and_where(Expr::col(Alias::new("owner_key")).eq(owner.unwrap_or(0)))
            .and_where(of_view().not())
            .limit(1)
            .take();
        if connection.fetch_optional::<(i64,)>(&other).await?.is_some() {
            return Err(Problems::one(Self::TAKEN.0, Self::TAKEN.1).into());
        }
        if self.name_copy == 0 {
            return Ok(());
        }
        let update = Query::update()
            .table(table())
            .value(Alias::new("name_copy"), 0)
            .and_where(of_view())
            .take();
        connection.execute(&update).await.map_err(taken::<Self>)?;
        Ok(())
    }
}

async fn write_rules(
    connection: &mut Connection,
    view: i64,
    rules: &[FilterRule],
) -> Result<(), Error> {
    let delete = Query::delete()
        .from_table(Alias::new(RULES))
        .and_where(Expr::col(Alias::new("saved_view_id")).eq(view))
        .take();
    connection.execute(&delete).await?;
    let mut rules = (0_i32..).zip(rules).peekable();
    while rules.peek().is_some() {
        let mut insert = Query::insert()
            .into_table(Alias::new(RULES))
            .columns(["saved_view_id", "position", "rule_type", "value"].map(Alias::new))
            .take();
        for (position, rule) in rules.by_ref().take(RULES_AT_ONCE) {
            insert.values_panic([
                view.into(),
                position.into(),
                rule.rule_type.into(),
                rule.value.as_deref().into(),
            ]);
        }
        connection.execute(&insert).await?;
    }
    Ok(())
}

/// Keeps these custom fields from going away until the end of the transaction.
/// Other views can still get them at the same time.
async fn hold_fields(connection: &mut Connection, fields: BTreeSet<i64>) -> Result<(), Error> {
    if fields.is_empty() {
        return Ok(());
    }
    let fields: Vec<_> = fields.into_iter().collect();
    let id = || Expr::col(Alias::new("id"));
    let hold = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new(Kind::CustomField.place().table))
        .and_where(connection.system().id_in_set(id(), &fields))
        .order_by(Alias::new("id"), Direction::Asc)
        .lock(LockType::Share)
        .take();
    connection.fetch_all::<(i64,)>(&hold).await?;
    Ok(())
}

/// Saved views lose the column of a custom field that is deleted. A view that is
/// sorted by the field is sorted by the date of the documents then. The filter
/// rules stay, because a view without its rule would show more documents than
/// before. The caller has locked the field.
pub(crate) async fn forget_field(connection: &mut Connection, field: i64) -> Result<(), Error> {
    let table = || Alias::new(Kind::SavedView.place().table);
    let name = field_column(field);
    let (sort_field, display_fields) = (Alias::new("sort_field"), Alias::new("display_fields"));
    // Whoever changes one of these views at this moment is the first one, or
    // sees the result of this.
    let affected = Query::select()
        .columns([Alias::new("id"), sort_field.clone(), display_fields.clone()])
        .from(table())
        .and_where(
            Expr::col(sort_field.clone())
                .eq(name.as_str())
                .or(Expr::col(display_fields.clone()).like(format!("%\"{name}\"%"))),
        )
        .order_by(Alias::new("id"), Direction::Asc)
        .lock(LockType::Update)
        .take();
    type Row = (i64, Option<String>, Option<String>);
    let affected: Vec<Row> = connection.fetch_all(&affected).await?;
    for (view, order, columns) in affected {
        let mut update = Query::update().table(table()).take();
        if order.is_some_and(|order| order == name) {
            update.value(sort_field.clone(), USUAL_ORDER);
        }
        let columns = columns.and_then(|text| serde_json::from_str::<Vec<Value>>(&text).ok());
        if let Some(mut columns) = columns {
            columns.retain(|column| *column != name.as_str());
            let columns = (!columns.is_empty()).then(|| Value::from(columns).to_string());
            update.value(display_fields.clone(), columns);
        }
        if update.get_values().is_empty() {
            continue;
        }
        update.and_where(Expr::col(Alias::new("id")).eq(view));
        connection.execute(&update).await?;
    }
    Ok(())
}
