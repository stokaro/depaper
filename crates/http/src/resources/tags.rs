use depaper_core::{Order, Tag, TagInput};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value};

use super::label::{self, LabelJson, NAME_FILTERS};
use crate::api::{Call, EditableResource, Failure, Fields, Filters, Resource, Shown};

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "Tag")]
pub(crate) struct TagJson {
    #[serde(flatten)]
    label: LabelJson,
    /// `#RRGGBB`
    color: String,
    /// Black or white, whatever is readable on the color
    text_color: &'static str,
    is_inbox_tag: bool,
    /// Missing in the answer to a creation.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "i64")]
    document_count: Option<i64>,
    /// The ID of the tag above this one
    parent: Option<i64>,
    /// The tags below this one, in the order of the list
    children: Vec<Shown<Tag>>,
}

impl Resource for Tag {
    const PATHS: [&'static str; 2] = ["tags/", "tags/{id}/"];
    type Json = TagJson;
    const ORDERS: &'static [(&'static str, Order<Self>)] = &[
        ("name", Self::BY_NAME),
        ("color", Self::BY_COLOR),
        ("matching_algorithm", Self::BY_MATCH_ALGORITHM),
        ("match", Self::BY_MATCH_TEXT),
        ("document_count", Self::BY_DOCUMENT_COUNT),
    ];
    const DEFAULT_ORDER: &'static [Order<Self>] = &[Self::BY_NAME];

    fn json(self, call: &Call) -> Result<TagJson, Failure> {
        let text_color = self.text_color();
        let children = self.children.into_iter();
        let children = children.map(|child| Shown::new(child, call));
        Ok(TagJson {
            label: self.label.into(),
            color: self.color,
            text_color,
            is_inbox_tag: self.is_inbox_tag,
            document_count: (!call.is_creation()).then_some(self.document_count),
            parent: self.parent_id,
            children: children.collect::<Result<_, _>>()?,
        })
    }

    fn filters(filters: &mut Filters<'_, Self>) {
        filters.ids();
        filters.name(NAME_FILTERS, Self::with_name);
        let text = "Only tags without a parent, or only the others";
        filters.boolean("is_root", text, Self::is_root);
    }
}

impl EditableResource for Tag {
    const CHECKS_CHANGES: bool = true;

    fn expected_fields(&self) -> Map<String, Value> {
        let mut fields = label::expected_fields(&self.label);
        fields.insert("color".into(), self.color.as_str().into());
        fields.insert("is_inbox_tag".into(), self.is_inbox_tag.into());
        fields.insert("parent".into(), self.parent_id.into());
        fields
    }

    fn input(fields: &mut Fields<'_>) -> TagInput {
        TagInput {
            label: label::input(fields),
            color: fields.field("color").text(7),
            is_inbox_tag: fields.field("is_inbox_tag").boolean(),
            parent_id: fields.field("parent").or_null(|field| field.id()),
        }
    }
}
