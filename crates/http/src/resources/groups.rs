use depaper_core::{Group, GroupInput, Order};
use schemars::JsonSchema;
use serde::Serialize;

use super::label::NAME_FILTERS;
use crate::api::{Call, EditableResource, Failure, Fields, Filters, Resource};

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "Group")]
pub(crate) struct GroupJson {
    id: i64,
    name: String,
    /// Codes such as `view_document`
    permissions: Vec<String>,
}

impl Resource for Group {
    const PATHS: [&'static str; 2] = ["groups/", "groups/{id}/"];
    type Json = GroupJson;
    const ORDERS: &'static [(&'static str, Order<Self>)] = &[("name", Self::BY_NAME)];
    const DEFAULT_ORDER: &'static [Order<Self>] = &[Self::BY_NAME];

    fn json(self, _: &Call) -> Result<GroupJson, Failure> {
        Ok(GroupJson {
            id: self.id,
            name: self.name,
            permissions: self.permissions,
        })
    }

    fn filters(filters: &mut Filters<'_, Self>) {
        filters.name(NAME_FILTERS, Self::with_name);
    }
}

impl EditableResource for Group {
    fn input(fields: &mut Fields<'_>) -> GroupInput {
        GroupInput {
            name: fields.field("name").required().text(150),
            permissions: fields.field("permissions").required().texts(),
        }
    }
}
