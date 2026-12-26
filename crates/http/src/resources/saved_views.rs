//! Saved views: filters of the document list with a name. The server does not
//! run them.

use depaper_core::{FilterRule, Order, SavedView, SavedViewInput};
use schemars::JsonSchema;
use serde::Serialize;

use crate::api::{Call, EditableResource, Failure, Fields, Filters, Resource, Version};

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "SavedView")]
pub(crate) struct SavedViewJson {
    id: i64,
    name: String,
    /// The name of a picture
    icon: String,
    /// A value of `ordering` in the document list, without a minus. Without it,
    /// the client uses its own order.
    sort_field: Option<String>,
    sort_reverse: bool,
    filter_rules: Vec<FilterRuleJson>,
    page_size: Option<i32>,
    #[schemars(extend("enum" = SavedView::DISPLAY_MODES))]
    display_mode: Option<String>,
    /// The columns, for example `title` and `custom_field_3`
    display_fields: Option<Vec<String>>,
    /// Whether the user has the view on the dashboard. Only in version 9. In
    /// version 10, `/api/ui_settings/` has a list of these views.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "bool")]
    show_on_dashboard: Option<bool>,
    /// The same for the sidebar. Only in version 9.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "bool")]
    show_in_sidebar: Option<bool>,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "SavedViewFilterRule")]
struct FilterRuleJson {
    /// The number of a parameter of the document list, from 0 to 50
    rule_type: i32,
    /// The value of the parameter. Yes and no are `true` and `false`.
    value: Option<String>,
}

impl Resource for SavedView {
    const PATHS: [&'static str; 2] = ["saved_views/", "saved_views/{id}/"];
    type Json = SavedViewJson;
    const ORDERS: &'static [(&'static str, Order<Self>)] = &[("name", Self::BY_NAME)];
    const DEFAULT_ORDER: &'static [Order<Self>] = &[Self::BY_NAME];

    fn json(self, call: &Call) -> Result<SavedViewJson, Failure> {
        let has_flags = call.request.version < Version::V10;
        let rules = self.rules.iter().map(|rule| FilterRuleJson {
            rule_type: rule.rule_type,
            value: rule.value.clone(),
        });
        Ok(SavedViewJson {
            id: self.id,
            filter_rules: rules.collect(),
            page_size: self.page_size,
            display_fields: self.display_fields(),
            show_on_dashboard: has_flags.then_some(self.is_on_dashboard),
            show_in_sidebar: has_flags.then_some(self.is_in_sidebar),
            sort_reverse: self.sort_reverse,
            name: self.name,
            icon: self.icon,
            sort_field: self.sort_field,
            display_mode: self.display_mode,
        })
    }

    fn filters(_: &mut Filters<'_, Self>) {}
}

impl EditableResource for SavedView {
    /// v3.6.3 keeps the owner of a view, unlike that of a tag.
    const PUT_REMOVES_OWNER: bool = false;

    fn input(fields: &mut Fields<'_>) -> SavedViewInput {
        let icons = Self::ICONS.map(|name| (name, name));
        let modes = Self::DISPLAY_MODES.map(|name| (name, name));
        let mut input = SavedViewInput {
            name: fields.field("name").required().text(Self::LONGEST_NAME),
            icon: fields.field("icon").word(&icons),
            sort_field: fields
                .field("sort_field")
                .about("A value of `ordering` in the document list, without a minus")
                .text_or_null(Self::LONGEST_SORT_FIELD),
            sort_reverse: fields.field("sort_reverse").boolean(),
            page_size: fields
                .field("page_size")
                .number_or_null(1..=i32::MAX.into())
                .map(|size| size.and_then(|size| size.try_into().ok())),
            display_mode: fields
                .field("display_mode")
                .or_null(|field| field.word(&modes)),
            display_fields: fields
                .field("display_fields")
                .about("Names of columns, for example `title` and `custom_field_3`")
                .or_null(|field| field.texts())
                .map(Option::unwrap_or_default),
            rules: fields
                .field("filter_rules")
                .required()
                .objects(rule)
                .map(|rules| rules.into_iter().flatten().collect()),
            is_on_dashboard: None,
            is_in_sidebar: None,
        };
        // In version 10, these are a part of the preferences.
        if fields.are_for(Version::V9) {
            let about = "Only in version 9, and only for the user who asks";
            let dashboard = fields.field("show_on_dashboard").about(about);
            input.is_on_dashboard = dashboard.boolean();
            let sidebar = fields.field("show_in_sidebar").about(about);
            input.is_in_sidebar = sidebar.boolean();
        }
        input
    }
}

fn rule(fields: &mut Fields<'_>) -> Option<FilterRule> {
    let types = (0..).zip(SavedView::RULE_PARAMETERS);
    let types: Vec<_> = types.map(|(number, name)| (number, name, number)).collect();
    let rule_type = fields.field("rule_type").required().choice(&types);
    let value = fields.field("value").text_or_null(SavedView::LONGEST_VALUE);
    Some(FilterRule {
        rule_type: i32::try_from(rule_type?).ok()?,
        value: value.flatten(),
    })
}
