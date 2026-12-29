use std::collections::BTreeMap;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order as SortOrder, Query};
use depaper_database::{Connection, FromRow, folded};
use depaper_texts::Text;

use crate::document::touch;
use crate::label::{Label, LabelInput};
use crate::object::{self, Change, existing, read_rows, visible};
use crate::tree::Tree;
use crate::workflow::run::start_later;
use crate::{
    Actor, Archive, Column, Editable, Error, Filter, Found, Kind, Object, Order, Problems, Reading,
    SharingInput, TextMatch, Written, history, label, search, sharing,
};

/// The levels of the tree, with the root as the first one.
const LEVELS: usize = 5;

const DEFAULT_COLOR: &str = "#a6cee3";

/// A word for documents. A document can have many tags, and tags can be below
/// each other.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Tag {
    #[sqlx(flatten)]
    pub label: Label,
    /// `#RRGGBB`, unless an old installation has something else.
    pub color: String,
    /// Whether new documents get the tag.
    pub is_inbox_tag: bool,
    pub parent_id: Option<i64>,
    /// The documents with this tag that the reader can see.
    pub document_count: i64,
    /// The tags below this one that the reader can see.
    #[sqlx(skip)]
    pub children: Vec<Found<Tag>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TagInput {
    pub label: LabelInput,
    pub color: Option<String>,
    pub is_inbox_tag: Option<bool>,
    pub parent_id: Option<Option<i64>>,
}

impl Tag {
    pub const BY_NAME: Order<Self> = Order::by("name_sort");
    pub const BY_COLOR: Order<Self> = Order::by("color");
    pub const BY_MATCH_TEXT: Order<Self> = Order::by("match_text");
    pub const BY_MATCH_ALGORITHM: Order<Self> = Order::by("match_algorithm");
    pub const BY_DOCUMENT_COUNT: Order<Self> = Order::by("document_count");

    pub fn with_name(name: TextMatch) -> Filter<Self> {
        Filter::text("name_fold", name)
    }

    /// Only tags without a parent, or only the others.
    pub fn is_root(is_root: bool) -> Filter<Self> {
        Filter::new(move |_, _| {
            let parent = Self::KIND.column("parent_id");
            let condition = match is_root {
                true => parent.is_null(),
                false => parent.is_not_null(),
            };
            condition.into()
        })
    }

    /// The color of a text on this tag: black or white.
    pub fn text_color(&self) -> &'static str {
        let dark = channels(&self.color).is_some_and(|channels| {
            let [red, green, blue] = channels.map(|channel| (f64::from(channel) / 256.0).powi(2));
            (0.299 * red + 0.587 * green + 0.114 * blue).sqrt() < 0.53
        });
        if dark { "#ffffff" } else { "#000000" }
    }
}

/// The parts of a color `#RRGGBB`.
fn channels(color: &str) -> Option<[u8; 3]> {
    let digits = color.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |start: usize| u8::from_str_radix(&digits[start..start + 2], 16).ok();
    Some([channel(0)?, channel(2)?, channel(4)?])
}

impl Object for Tag {
    const KIND: Kind = Kind::Tag;
    const IS_TREE: bool = true;
    type Details = ();

    fn columns(reader: &Actor) -> Vec<Column> {
        let documents = label::documents_of_row(reader, Self::KIND)
            .expr(Kind::Document.column("id").count())
            .take();
        let mut columns: Vec<_> = Label::COLUMNS
            .into_iter()
            .chain(["color", "is_inbox_tag", "parent_id"])
            .map(|name| Column::stored(Self::KIND, name))
            .collect();
        columns.push(Column::computed("document_count", documents.into()));
        columns
    }

    fn id(&self) -> i64 {
        self.label.id
    }

    async fn complete(
        connection: &mut Connection,
        reading: &Reading<'_, Self>,
        tags: &mut [Self],
    ) -> Result<(), Error> {
        let order = match reading.order {
            [] => &[Self::BY_NAME],
            order => order,
        };
        let mut children: BTreeMap<i64, Vec<Found<Self>>> = BTreeMap::new();
        let mut parents: Vec<_> = tags.iter().map(Self::id).collect();
        for _ in 1..LEVELS {
            if parents.is_empty() {
                break;
            }
            let of_parents = connection
                .system()
                .id_in_set(Self::KIND.column("parent_id"), &parents);
            let mut rows = visible::<Self>(reading.actor);
            rows.and_where(of_parents);
            object::sort(connection, &mut rows, reading.actor, order).await?;
            let level = read_rows(connection, reading, rows).await?;
            children.extend(parents.iter().map(|parent| (*parent, Vec::new())));
            parents = level.iter().map(|tag| tag.object.id()).collect();
            parents.retain(|tag| !children.contains_key(tag));
            for tag in level {
                let parent = tag.object.parent_id.and_then(|id| children.get_mut(&id));
                parent
                    .into_iter()
                    .for_each(|children| children.push(tag.clone()));
            }
        }
        for tag in tags {
            tag.children = branch(&children, tag.id(), LEVELS);
        }
        Ok(())
    }
}

/// The children of a tag with their own ones.
fn branch(all: &BTreeMap<i64, Vec<Found<Tag>>>, tag: i64, levels: usize) -> Vec<Found<Tag>> {
    let mut children = match all.get(&tag) {
        Some(children) if levels > 1 => children.clone(),
        _ => return Vec::new(),
    };
    for child in &mut children {
        child.object.children = branch(all, child.object.id(), levels - 1);
    }
    children
}

impl Editable for Tag {
    const TAKEN: (&'static str, Text) = Label::TAKEN;
    type Input = TagInput;

    fn changed(old: Option<&Self>, input: TagInput) -> Result<Self, Problems> {
        let mut problems = Problems::default();
        let color = input.color.or(old.map(|old| old.color.clone()));
        let color = color.unwrap_or_else(|| DEFAULT_COLOR.into());
        // An old installation can have a color that breaks the rule.
        if channels(&color).is_none() && old.is_none_or(|old| old.color != color) {
            problems.add("color", Text::WrongColor);
        }
        let label = match Label::changed(old.map(|old| &old.label), input.label) {
            Ok(label) => label,
            Err(others) => {
                problems.extend(others);
                return Err(problems);
            }
        };
        problems.into_result(Self {
            label,
            color,
            is_inbox_tag: input
                .is_inbox_tag
                .or(old.map(|old| old.is_inbox_tag))
                .unwrap_or(false),
            parent_id: input
                .parent_id
                .unwrap_or_else(|| old.and_then(|old| old.parent_id)),
            document_count: old.map_or(0, |old| old.document_count),
            children: Vec::new(),
        })
    }

    fn values(&self) -> Vec<(&'static str, Expr)> {
        let mut values = self.label.values();
        values.extend([
            ("color", self.color.as_str().into()),
            ("is_inbox_tag", self.is_inbox_tag.into()),
            ("parent_id", self.parent_id.into()),
        ]);
        values
    }

    async fn check(
        connection: &mut Connection,
        actor: &Actor,
        old: Option<&Self>,
        new: Option<&Self>,
    ) -> Result<(), Error> {
        let Some(new) = new else {
            return check_deletion(connection, actor, old).await;
        };
        let old_parent = old.and_then(|old| old.parent_id);
        let Some(parent) = new.parent_id.filter(|parent| Some(*parent) != old_parent) else {
            return Ok(());
        };
        actor
            .check_references(connection, "parent", Self::KIND, &[], &[parent])
            .await?
            .into_result(())?;
        let tree = Tree::read(connection, existing::<Self>(), Self::KIND).await?;
        match problem(&tree, old.map(Self::id), parent) {
            Some(problem) => Err(Problems::one("parent", problem).into()),
            None => Ok(()),
        }
    }

    async fn hold_documents(
        connection: &mut Connection,
        id: i64,
        change: Option<(&Self, &Self::Input)>,
    ) -> Result<(), Error> {
        let stays = |(old, new): (&Self, &TagInput)| {
            new.parent_id.is_none_or(|parent| parent == old.parent_id)
        };
        if change.is_some_and(stays) {
            return Ok(());
        }
        let tree = Tree::read(connection, existing::<Self>(), Self::KIND).await?;
        let mut branch = vec![id];
        tree.add_descendants(&mut branch);
        label::hold_documents(connection, Self::KIND, &branch).await
    }

    async fn save_parts(
        &self,
        change: &mut Change<'_>,
        id: i64,
        old: Option<&Self>,
    ) -> Result<(), Error> {
        let Some(old) = old.filter(|old| old.parent_id != self.parent_id) else {
            return Ok(());
        };
        let tree = Tree::read(change.connection, existing::<Self>(), Self::KIND).await?;
        add_to_documents(change, old.id(), &tree.ancestors(id)).await
    }

    async fn before_deletion(&self, change: &mut Change<'_>) -> Result<(), Error> {
        let tree = Tree::read(change.connection, existing::<Self>(), Self::KIND).await?;
        let mut branch = vec![self.label.clone()];
        let descendants = tree.descendants(self.id());
        branch.extend(label::read(change.connection, Self::KIND, &descendants).await?);
        let all: Vec<_> = branch.iter().collect();
        label::before_deletion(change, Self::KIND, &all).await?;
        // The lowest ones first, because a tag cannot lose its parent.
        for tag in descendants.into_iter().rev() {
            sharing::remove(change.connection, "tag", tag).await?;
            let delete = Query::delete()
                .from_table(Alias::new("depaper_tags"))
                .and_where(Expr::col(Alias::new("id")).eq(tag))
                .take();
            change.connection.execute(&delete).await?;
        }
        Ok(())
    }
}

/// Why a tag cannot be below this parent.
fn problem(tree: &Tree, tag: Option<i64>, parent: i64) -> Option<Text> {
    if tag == Some(parent) {
        return Some(Text::OwnParent);
    }
    if tag.is_some_and(|tag| tree.ancestors(parent).contains(&tag)) {
        return Some(Text::ParentBelow);
    }
    let height = tag.map_or(1, |tag| tree.height(tag));
    (tree.level(parent) + height > LEVELS).then_some(Text::TooManyLevels { levels: LEVELS })
}

/// Whoever deletes a tag deletes all tags below it, also the hidden ones. So a
/// hidden one refuses this too, although `Allowed::delete` does not know it.
async fn check_deletion(
    connection: &mut Connection,
    actor: &Actor,
    tag: Option<&Tag>,
) -> Result<(), Error> {
    let held = object::held::<Tag>(connection, actor, existing::<Tag>()).await?;
    match tag.is_some_and(|tag| held.contains(&tag.id())) {
        true => Err(Error::Forbidden(Text::TagsOfOthers)),
        false => Ok(()),
    }
}

/// Adds tags to all documents that have a tag, also to the ones in the trash.
async fn add_to_documents(change: &mut Change<'_>, tag: i64, added: &[i64]) -> Result<(), Error> {
    if added.is_empty() {
        return Ok(());
    }
    let system = change.connection.system();
    let documents = label::documents_with(system, Tag::KIND, &[tag]);
    label::lock_documents(change.connection, documents.clone()).await?;
    search::update_later(change.connection, documents).await?;
    for added in label::read(change.connection, Tag::KIND, added).await? {
        let (tags, id) = (
            Alias::new("depaper_document_tags"),
            Alias::new("document_id"),
        );
        let have_it = Query::select()
            .column(id.clone())
            .from(tags.clone())
            .and_where(Expr::col(Alias::new("tag_id")).eq(added.id))
            .take();
        let documents = Query::select()
            .expr_as(Expr::col(id.clone()), Alias::new("id"))
            .from(tags.clone())
            .and_where(Expr::col(Alias::new("tag_id")).eq(tag))
            .and_where(Expr::col(id.clone()).not_in_subquery(have_it))
            .take();
        let changes = history::tags(true, &[&added]);
        history::record_for_all(change, documents.clone(), &changes).await?;
        touch(change.connection, documents.clone()).await?;
        start_later(change.connection, documents.clone()).await?;
        let rows = Query::select()
            .column(Alias::new("id"))
            .expr(Expr::val(added.id))
            .from_subquery(documents, Alias::new("without"))
            .take();
        let insert = Query::insert()
            .into_table(tags)
            .columns([id, Alias::new("tag_id")])
            .select_from(rows)
            .expect("the query has two columns")
            .take();
        change.connection.execute(&insert).await?;
    }
    Ok(())
}

/// The most characters of the name of a tag.
const LONGEST_NAME: usize = 128;

impl Archive {
    /// The tag with this name, for a source that knows only names. Upper and
    /// lower case do not matter, and a tag that everybody can see comes first. If
    /// there is none, this creates one that belongs to nobody.
    pub async fn tag_named(&self, actor: &Actor, name: &str) -> Result<i64, Error> {
        self.find_or_create_tag(actor, Some(actor), name).await
    }

    /// An administrator enabled automatic tag creation. A matching name on a
    /// private tag must not give the sender access to it, even after a race.
    pub(crate) async fn tag_from_scan(&self, reader: &Actor, name: &str) -> Result<i64, Error> {
        let can_list = reader.may(crate::Right::To(crate::Action::View, Kind::Tag));
        self.find_or_create_tag(&Actor::system(), can_list.then_some(reader), name)
            .await
    }

    async fn tag_with_name(
        &self,
        reader: Option<&Actor>,
        name: &str,
    ) -> Result<Option<i64>, Error> {
        let column = |name| Kind::Tag.column(name);
        let mut allowed = match reader {
            Some(actor) => actor.visible(Kind::Tag),
            None => Actor::system()
                .visible(Kind::Tag)
                .and_where(column("owner_id").is_null())
                .take(),
        };
        let tag = allowed
            .expr(column("id"))
            .and_where(column("name_fold").eq(folded(name)))
            .order_by_expr(column("owner_id").is_not_null(), SortOrder::Asc)
            .order_by_expr(column("id"), SortOrder::Asc)
            .limit(1)
            .take();
        let mut connection = self.database().connection().await?;
        let tag: Option<(i64,)> = connection.fetch_optional(&tag).await?;
        Ok(tag.map(|(id,)| id))
    }

    async fn find_or_create_tag(
        &self,
        actor: &Actor,
        reader: Option<&Actor>,
        name: &str,
    ) -> Result<i64, Error> {
        if let Some(tag) = self.tag_with_name(reader, name).await? {
            return Ok(tag);
        }
        if name.chars().count() > LONGEST_NAME {
            let characters = LONGEST_NAME;
            return Err(Problems::one("name", Text::TextTooLong { characters }).into());
        }
        let input = TagInput {
            label: LabelInput {
                name: Some(name.into()),
                ..Default::default()
            },
            ..Default::default()
        };
        let of_nobody = SharingInput {
            owner: Some(None),
            grants: None,
        };
        match self.create::<Tag>(actor, input, of_nobody).await {
            Ok(Written::Shown(tag)) => Ok(tag.object.id()),
            Ok(Written::Hidden(id)) => Ok(id),
            // Somebody else has created it at this moment.
            Err(error @ Error::Invalid(_)) => self.tag_with_name(reader, name).await?.ok_or(error),
            Err(error) => Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_readable_on_the_color() {
        for (color, expected) in [
            ("#000000", "#ffffff"),
            ("#1f78b4", "#ffffff"),
            ("#808080", "#ffffff"),
            ("#878787", "#ffffff"),
            ("#0000ff", "#ffffff"),
            ("#33A02C", "#ffffff"),
            ("#888888", "#000000"),
            ("#ff0000", "#000000"),
            ("#00FF00", "#000000"),
            ("#ffffff", "#000000"),
            (DEFAULT_COLOR, "#000000"),
            // Only an old installation can have these.
            ("red", "#000000"),
            ("#000", "#000000"),
            ("#00000ü", "#000000"),
        ] {
            let input = TagInput {
                label: LabelInput {
                    name: Some("Tax".into()),
                    ..Default::default()
                },
                ..Default::default()
            };
            let tag = Tag {
                color: color.into(),
                ..Tag::changed(None, input).unwrap()
            };
            assert_eq!(tag.text_color(), expected, "{color}");
        }
    }
}
