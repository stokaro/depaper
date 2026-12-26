//! Mail rules: which mails of an account become documents.

use depaper_core::{MailRule, MailRuleInput, Order};
use schemars::JsonSchema;
use serde::Serialize;

use crate::api::{Call, EditableResource, Failure, Fields, Filters, Resource};

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "MailRule")]
pub(crate) struct MailRuleJson {
    id: i64,
    name: String,
    /// The ID of the mail account
    account: i64,
    enabled: bool,
    folder: String,
    filter_from: Option<String>,
    filter_to: Option<String>,
    filter_subject: Option<String>,
    filter_body: Option<String>,
    /// Patterns with `*` and `?`, separated by commas
    filter_attachment_filename_include: Option<String>,
    filter_attachment_filename_exclude: Option<String>,
    /// Days. 0 stands for no limit.
    maximum_age: i32,
    /// 1 delete, 2 move to a folder, 3 mark as read, 4 flag, 5 add a keyword
    action: i32,
    /// The folder or the keyword for the actions 2 and 5
    action_parameter: Option<String>,
    /// 1 the subject, 2 the name of the file, 3 nothing
    assign_title_from: i32,
    /// The IDs of tags
    assign_tags: Vec<i64>,
    /// 1 nothing, 2 the address of the sender, 3 the name of the sender, 4 the
    /// one in `assign_correspondent`
    assign_correspondent_from: i32,
    assign_correspondent: Option<i64>,
    assign_document_type: Option<i64>,
    /// Whether the documents get the owner of the rule
    assign_owner_from_rule: bool,
    /// The rules of an account run in the order of this number.
    order: i32,
    /// 1 attachments, 2 also files that are embedded in the text
    attachment_type: i32,
    /// 1 the attachments, 2 the whole mail, 3 both
    consumption_scope: i32,
    /// 0 the setting of the installation, 1 text and then HTML, 2 HTML and then
    /// text, 3 only HTML, 4 only text
    pdf_layout: i32,
    /// Whether the other rules do not run after this one has found something
    stop_processing: bool,
}

impl Resource for MailRule {
    const PATHS: [&'static str; 2] = ["mail_rules/", "mail_rules/{id}/"];
    type Json = MailRuleJson;
    const ORDERS: &'static [(&'static str, Order<Self>)] = &[];
    const DEFAULT_ORDER: &'static [Order<Self>] = &[Self::BY_POSITION];

    fn json(self, _: &Call) -> Result<MailRuleJson, Failure> {
        Ok(MailRuleJson {
            id: self.id,
            name: self.name,
            account: self.account_id,
            enabled: self.is_enabled,
            folder: self.folder,
            filter_from: self.filter_from,
            filter_to: self.filter_to,
            filter_subject: self.filter_subject,
            filter_body: self.filter_body,
            filter_attachment_filename_include: self.filter_attachment_filename_include,
            filter_attachment_filename_exclude: self.filter_attachment_filename_exclude,
            maximum_age: self.maximum_age_days,
            action: self.action,
            action_parameter: self.action_parameter,
            assign_title_from: self.assign_title_from,
            assign_tags: self.assign_tags,
            assign_correspondent_from: self.assign_correspondent_from,
            assign_correspondent: self.assign_correspondent_id,
            assign_document_type: self.assign_document_type_id,
            assign_owner_from_rule: self.assign_owner_from_rule,
            order: self.position,
            attachment_type: self.attachment_type,
            consumption_scope: self.consumption_scope,
            pdf_layout: self.pdf_layout,
            stop_processing: self.stop_processing,
        })
    }

    fn filters(_: &mut Filters<'_, Self>) {}
}

impl EditableResource for MailRule {
    fn input(fields: &mut Fields<'_>) -> MailRuleInput {
        let mut text = |name| fields.field(name).text_or_null(Self::LONGEST);
        let (filter_from, filter_to) = (text("filter_from"), text("filter_to"));
        let (filter_subject, filter_body) = (text("filter_subject"), text("filter_body"));
        let include = text("filter_attachment_filename_include");
        let exclude = text("filter_attachment_filename_exclude");
        let action_parameter = fields
            .field("action_parameter")
            .about(
                "The folder or the keyword. A request that sets `action` to 2 or 5 must have it. \
                 A keyword such as `apple:green` stands for a color of Apple Mail.",
            )
            .text_or_null(Self::LONGEST);
        let mut flag = |name| fields.field(name).boolean();
        let (is_enabled, stop_processing) = (flag("enabled"), flag("stop_processing"));
        let assign_owner_from_rule = flag("assign_owner_from_rule");
        let mut number = |name, numbers: &[(i32, &'static str)]| fields.field(name).one_of(numbers);
        let action = number("action", &Self::ACTIONS);
        let assign_title_from = number("assign_title_from", &Self::TITLES);
        let assign_correspondent_from = number("assign_correspondent_from", &Self::CORRESPONDENTS);
        let attachment_type = number("attachment_type", &Self::ATTACHMENTS);
        let consumption_scope = number("consumption_scope", &Self::SCOPES);
        let pdf_layout = number("pdf_layout", &Self::LAYOUTS);
        let mut reference = |name| fields.field(name).or_null(|field| field.id());
        let assign_correspondent_id = reference("assign_correspondent");
        let assign_document_type_id = reference("assign_document_type");
        MailRuleInput {
            name: fields.field("name").required().text(Self::LONGEST),
            account_id: fields.field("account").required().id(),
            is_enabled,
            folder: fields.field("folder").text(Self::LONGEST),
            filter_from,
            filter_to,
            filter_subject,
            filter_body,
            filter_attachment_filename_include: include,
            filter_attachment_filename_exclude: exclude,
            maximum_age_days: fields.field("maximum_age").number_in(0..=Self::LARGEST_AGE),
            action,
            action_parameter,
            assign_title_from,
            assign_correspondent_from,
            assign_correspondent_id,
            assign_document_type_id,
            assign_owner_from_rule,
            position: fields.field("order").number_in(Self::POSITIONS),
            attachment_type,
            consumption_scope,
            pdf_layout,
            stop_processing,
            assign_tags: fields.field("assign_tags").ids(),
        }
    }
}
