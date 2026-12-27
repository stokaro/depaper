//! The definitions of custom fields. The values are a part of the documents.

use depaper_core::{CustomField, CustomFieldInput, DataType, Order};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use super::label::NAME_FILTERS;
use crate::api::{Call, EditableResource, Failure, Fields, Filters, Resource};

/// The field with the choices that a change may take away. It is an addition
/// of Depaper.
const REMOVED_OPTIONS: &str = "removed_options";

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "CustomField")]
pub(crate) struct CustomFieldJson {
    id: i64,
    name: String,
    #[schemars(extend("enum" = DataType::NAMES.map(|(name, _)| name)))]
    data_type: String,
    /// The settings of the types `select` and `monetary`
    #[schemars(with = "Option<ExtraDataSchema>")]
    extra_data: Value,
    /// Missing in the answer to a creation.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "i64")]
    document_count: Option<i64>,
}

/// The server keeps keys that it does not know.
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "CustomFieldExtraData", extend("additionalProperties" = true))]
struct ExtraDataSchema {
    /// The choices of a `select` field
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Vec<OptionSchema>")]
    select_options: Option<Vec<OptionSchema>>,
    /// The currency for new values of a `monetary` field
    #[serde(skip_serializing_if = "Option::is_none")]
    default_currency: Option<String>,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "CustomFieldOption", extend("additionalProperties" = true))]
struct OptionSchema {
    /// The value in the documents. The server gives an ID to a new choice.
    id: String,
    label: String,
}

impl Resource for CustomField {
    const PATHS: [&'static str; 2] = ["custom_fields/", "custom_fields/{id}/"];
    type Json = CustomFieldJson;
    const ORDERS: &'static [(&'static str, Order<Self>)] = &[
        ("id", Self::BY_ID),
        ("name", Self::BY_NAME),
        ("data_type", Self::BY_DATA_TYPE),
        ("document_count", Self::BY_DOCUMENT_COUNT),
    ];
    const DEFAULT_ORDER: &'static [Order<Self>] = &[Self::BY_NAME];

    fn json(self, call: &Call) -> Result<CustomFieldJson, Failure> {
        let extra_data = self.extra_data();
        Ok(CustomFieldJson {
            id: self.id,
            name: self.name,
            data_type: self.data_type,
            extra_data,
            document_count: (!call.is_creation()).then_some(self.document_count),
        })
    }

    fn filters(filters: &mut Filters<'_, Self>) {
        filters.ids();
        filters.name(NAME_FILTERS, Self::with_name);
    }
}

impl EditableResource for CustomField {
    fn input(fields: &mut Fields<'_>) -> CustomFieldInput {
        let name = fields.field("name").required().text(Self::LONGEST_NAME);
        let data_type = fields.field("data_type").required();
        let data_type = data_type.word(&DataType::NAMES);
        let extra_data = fields.field("extra_data");
        let extra_data = extra_data.or_null(|field| field.object_or_any());
        let about = "Only Depaper has it. The IDs of the choices that go away on purpose. If the \
                     field has another choice that is not in `select_options`, the answer is 409 \
                     and nothing changes.";
        let removed_choices = fields.field(REMOVED_OPTIONS).about(about).texts();
        CustomFieldInput {
            name,
            data_type,
            // `PUT` sends the whole field, so a choice field needs its list.
            extra_data: match data_type {
                Some(DataType::Select) if !fields.is_partial() => Some(extra_data.flatten()),
                _ => extra_data,
            }
            .map(Option::unwrap_or_default),
            removed_choices,
        }
    }
}
