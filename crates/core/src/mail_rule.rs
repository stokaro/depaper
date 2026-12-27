//! Mail rules: which mails of an account become documents, and what happens to
//! the mail afterward.

use std::collections::{BTreeMap, BTreeSet};

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order as Direction, Query};
use depaper_database::{Connection, FromRow};
use depaper_texts::Text;

use crate::access::unknown;
use crate::mails;
use crate::object::Change;
use crate::{Access, Actor, Column, Editable, Error, Kind, Object, Order, Problems, Reading};

const TAGS: &str = "depaper_mail_rule_tags";

/// A keyword with this beginning stands for a color of Apple Mail.
pub(crate) const APPLE: &str = "apple:";
/// The colors. Apple Mail gives them the numbers from 0 to 6 in this order.
const APPLE_COLORS: [&str; 7] = ["red", "orange", "yellow", "green", "blue", "violet", "grey"];
/// Each keyword is one bit of the number, and the first one is the lowest.
const APPLE_BITS: [&str; 3] = ["$MailFlagBit0", "$MailFlagBit1", "$MailFlagBit2"];

/// The keywords of a color, if Apple Mail has it. A mail with a color also has the
/// usual flag.
pub(crate) fn keywords_of(color: &str) -> Option<Vec<&'static str>> {
    let mut colors = APPLE_COLORS.iter();
    let number = colors.position(|name| name.eq_ignore_ascii_case(color))?;
    let bits = APPLE_BITS.iter().enumerate();
    let set = bits.filter(|(bit, _)| number >> bit & 1 == 1);
    Some(set.map(|(_, keyword)| *keyword).collect())
}

/// Which mails of an account become documents, and how.
///
/// An old installation can have numbers outside of the limits of the API.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct MailRule {
    pub id: i64,
    pub name: String,
    pub account_id: i64,
    pub is_enabled: bool,
    pub folder: String,
    pub filter_from: Option<String>,
    pub filter_to: Option<String>,
    pub filter_subject: Option<String>,
    pub filter_body: Option<String>,
    pub filter_attachment_filename_include: Option<String>,
    pub filter_attachment_filename_exclude: Option<String>,
    /// 0 stands for no limit.
    pub maximum_age_days: i32,
    /// A number of [`MailRule::ACTIONS`].
    pub action: i32,
    /// The folder or the keyword for the action.
    pub action_parameter: Option<String>,
    /// A number of [`MailRule::TITLES`].
    pub assign_title_from: i32,
    /// A number of [`MailRule::CORRESPONDENTS`].
    pub assign_correspondent_from: i32,
    pub assign_correspondent_id: Option<i64>,
    pub assign_document_type_id: Option<i64>,
    pub assign_owner_from_rule: bool,
    /// The rules of an account run in the order of this number.
    pub position: i32,
    /// A number of [`MailRule::ATTACHMENTS`].
    pub attachment_type: i32,
    /// A number of [`MailRule::SCOPES`].
    pub consumption_scope: i32,
    /// A number of [`MailRule::LAYOUTS`].
    pub pdf_layout: i32,
    pub stop_processing: bool,
    /// The IDs of the tags for the documents, in their order.
    #[sqlx(skip)]
    pub assign_tags: Vec<i64>,
}

/// A change of a rule. A field with `None` keeps its value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MailRuleInput {
    pub name: Option<String>,
    pub account_id: Option<i64>,
    pub is_enabled: Option<bool>,
    pub folder: Option<String>,
    pub filter_from: Option<Option<String>>,
    pub filter_to: Option<Option<String>>,
    pub filter_subject: Option<Option<String>>,
    pub filter_body: Option<Option<String>>,
    pub filter_attachment_filename_include: Option<Option<String>>,
    pub filter_attachment_filename_exclude: Option<Option<String>>,
    pub maximum_age_days: Option<i32>,
    pub action: Option<i32>,
    pub action_parameter: Option<Option<String>>,
    pub assign_title_from: Option<i32>,
    pub assign_correspondent_from: Option<i32>,
    pub assign_correspondent_id: Option<Option<i64>>,
    pub assign_document_type_id: Option<Option<i64>>,
    pub assign_owner_from_rule: Option<bool>,
    pub position: Option<i32>,
    pub attachment_type: Option<i32>,
    pub consumption_scope: Option<i32>,
    pub pdf_layout: Option<i32>,
    pub stop_processing: Option<bool>,
    /// The complete new list.
    pub assign_tags: Option<Vec<i64>>,
}

impl MailRule {
    pub const BY_POSITION: Order<Self> = Order::by("position");

    /// The longest text of each field.
    pub const LONGEST: usize = 256;
    pub const LARGEST_AGE: i32 = 32_767;
    pub const POSITIONS: std::ops::RangeInclusive<i32> = -32_768..=32_767;

    /// What happens to the mail, with the numbers of the API. The same holds for
    /// the lists below.
    pub const ACTIONS: [(i32, &'static str); 5] = [
        (Self::DELETE, "Delete"),
        (Self::MOVE, "Move to a folder"),
        (3, "Mark as read"),
        (4, "Flag"),
        (Self::TAG, "Add a keyword"),
    ];
    pub(crate) const DELETE: i32 = 1;
    pub(crate) const MOVE: i32 = 2;
    pub(crate) const TAG: i32 = 5;

    /// `consumption_scope`: only the files of the mail, or only the mail itself.
    pub(crate) const ONLY_FILES: i32 = 1;
    pub(crate) const ONLY_MAIL: i32 = 2;
    /// `attachment_type`: also the files in the text of the mail.
    pub(crate) const ALL_FILES: i32 = 2;

    pub const TITLES: [(i32, &'static str); 3] =
        [(1, "Subject"), (2, "Name of the file"), (3, "None")];

    pub const CORRESPONDENTS: [(i32, &'static str); 4] = [
        (1, "None"),
        (2, "Address of the sender"),
        (3, "Name of the sender"),
        (4, "The one in assign_correspondent"),
    ];

    pub const ATTACHMENTS: [(i32, &'static str); 2] =
        [(1, "Attachments"), (2, "Attachments and embedded files")];

    pub const SCOPES: [(i32, &'static str); 3] =
        [(1, "Attachments"), (2, "Mail"), (3, "Mail and attachments")];

    pub const LAYOUTS: [(i32, &'static str); 5] = [
        (0, "Setting of the installation"),
        (1, "Text, then HTML"),
        (2, "HTML, then text"),
        (3, "HTML"),
        (4, "Text"),
    ];

    /// Whether the parameter is a color that Apple Mail does not have.
    fn has_unknown_color(&self) -> bool {
        let parameter = self.action_parameter.as_deref().unwrap_or_default();
        let color = parameter.strip_prefix(APPLE);
        self.action == Self::TAG && color.is_some_and(|color| keywords_of(color).is_none())
    }

    fn action(&self) -> (i32, Option<&str>) {
        (self.action, self.action_parameter.as_deref())
    }
}

impl Object for MailRule {
    const KIND: Kind = Kind::MailRule;
    type Details = ();

    fn columns(_: &Actor) -> Vec<Column> {
        [
            "id",
            "name",
            "account_id",
            "is_enabled",
            "folder",
            "filter_from",
            "filter_to",
            "filter_subject",
            "filter_body",
            "filter_attachment_filename_include",
            "filter_attachment_filename_exclude",
            "maximum_age_days",
            "action",
            "action_parameter",
            "assign_title_from",
            "assign_correspondent_from",
            "assign_correspondent_id",
            "assign_document_type_id",
            "assign_owner_from_rule",
            "position",
            "attachment_type",
            "consumption_scope",
            "pdf_layout",
            "stop_processing",
        ]
        .map(|name| Column::stored(Self::KIND, name))
        .into()
    }

    fn id(&self) -> i64 {
        self.id
    }

    async fn complete(
        connection: &mut Connection,
        _: &Reading<'_, Self>,
        rules: &mut [Self],
    ) -> Result<(), Error> {
        if rules.is_empty() {
            return Ok(());
        }
        let ids: Vec<_> = rules.iter().map(|rule| rule.id).collect();
        let rule = Expr::col(Alias::new("rule_id"));
        let tags = Query::select()
            .columns(["rule_id", "tag_id"].map(Alias::new))
            .from(Alias::new(TAGS))
            .and_where(connection.system().id_in_set(rule, &ids))
            .order_by(Alias::new("tag_id"), Direction::Asc)
            .take();
        let mut of_rules: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
        for (rule, tag) in connection.fetch_all::<(i64, i64)>(&tags).await? {
            of_rules.entry(rule).or_default().push(tag);
        }
        for rule in rules {
            rule.assign_tags = of_rules.remove(&rule.id).unwrap_or_default();
        }
        Ok(())
    }
}

impl Editable for MailRule {
    const TAKEN: (&'static str, Text) = ("error", Text::NameTaken);
    const TAKEN_BY_CHANGE: (&'static str, Text) = (Problems::WHOLE, Text::NameTaken);
    type Input = MailRuleInput;

    fn changed(old: Option<&Self>, input: MailRuleInput) -> Result<Self, Problems> {
        let mut problems = Problems::default();
        // A client says both together, so that an old parameter cannot get
        // another meaning.
        let parameter = input.action_parameter.as_ref();
        let has_parameter =
            parameter.is_some_and(|text| text.as_ref().is_some_and(|text| !text.is_empty()));
        if matches!(input.action, Some(Self::MOVE | Self::TAG)) && !has_parameter {
            problems.add(Problems::WHOLE, Text::ActionWithoutParameter);
        }
        let mut rule = match old {
            Some(old) => old.clone(),
            None => {
                if input.name.is_none() {
                    problems.add("name", Text::FieldRequired);
                }
                if input.account_id.is_none() {
                    problems.add("account", Text::FieldRequired);
                }
                Self::usual()
            }
        };
        macro_rules! set {
            ($($name:ident)*) => {
                $(if let Some(value) = input.$name {
                    rule.$name = value;
                })*
            };
        }
        set! {
            name account_id is_enabled folder filter_from filter_to filter_subject filter_body
            filter_attachment_filename_include filter_attachment_filename_exclude
            maximum_age_days action action_parameter assign_title_from assign_correspondent_from
            assign_correspondent_id assign_document_type_id assign_owner_from_rule position
            attachment_type consumption_scope pdf_layout stop_processing
        }
        if let Some(tags) = input.assign_tags {
            rule.assign_tags = BTreeSet::from_iter(tags).into_iter().collect();
        }
        // An old installation can have such a rule. It must not get in the way of
        // a change of the name.
        if rule.has_unknown_color() && old.map(Self::action) != Some(rule.action()) {
            let colors = APPLE_COLORS.join(", ");
            problems.add("action_parameter", Text::UnknownMailColor { colors });
        }
        problems.into_result(rule)
    }

    fn values(&self) -> Vec<(&'static str, Expr)> {
        let text = |text: &Option<String>| Expr::from(text.as_deref());
        vec![
            ("name", self.name.as_str().into()),
            ("account_id", self.account_id.into()),
            ("is_enabled", self.is_enabled.into()),
            ("folder", self.folder.as_str().into()),
            ("filter_from", text(&self.filter_from)),
            ("filter_to", text(&self.filter_to)),
            ("filter_subject", text(&self.filter_subject)),
            ("filter_body", text(&self.filter_body)),
            (
                "filter_attachment_filename_include",
                text(&self.filter_attachment_filename_include),
            ),
            (
                "filter_attachment_filename_exclude",
                text(&self.filter_attachment_filename_exclude),
            ),
            ("maximum_age_days", self.maximum_age_days.into()),
            ("action", self.action.into()),
            ("action_parameter", text(&self.action_parameter)),
            ("assign_title_from", self.assign_title_from.into()),
            (
                "assign_correspondent_from",
                self.assign_correspondent_from.into(),
            ),
            (
                "assign_correspondent_id",
                self.assign_correspondent_id.into(),
            ),
            (
                "assign_document_type_id",
                self.assign_document_type_id.into(),
            ),
            ("assign_owner_from_rule", self.assign_owner_from_rule.into()),
            ("position", self.position.into()),
            ("attachment_type", self.attachment_type.into()),
            ("consumption_scope", self.consumption_scope.into()),
            ("pdf_layout", self.pdf_layout.into()),
            ("stop_processing", self.stop_processing.into()),
        ]
    }

    /// A rule reads the mails of its account and can delete them. So whoever
    /// selects an account must have the right to change it. A reference that the
    /// rule has already stays allowed.
    async fn check(
        connection: &mut Connection,
        actor: &Actor,
        old: Option<&Self>,
        new: Option<&Self>,
    ) -> Result<(), Error> {
        let Some(new) = new else {
            return Ok(());
        };
        let mut problems = Problems::default();
        if old.is_none_or(|old| old.account_id != new.account_id) {
            let account = BTreeSet::from([new.account_id]);
            let missing = actor.without(connection, Access::Change, Kind::MailAccount, account);
            for id in missing.await? {
                problems.add("account", unknown(Kind::MailAccount, id));
            }
        }
        let ids = |id: Option<i64>| id.into_iter().collect::<Vec<_>>();
        for (field, kind, before, now) in [
            (
                "assign_tags",
                Kind::Tag,
                old.map(|old| old.assign_tags.clone()),
                new.assign_tags.clone(),
            ),
            (
                "assign_correspondent",
                Kind::Correspondent,
                old.map(|old| ids(old.assign_correspondent_id)),
                ids(new.assign_correspondent_id),
            ),
            (
                "assign_document_type",
                Kind::DocumentType,
                old.map(|old| ids(old.assign_document_type_id)),
                ids(new.assign_document_type_id),
            ),
        ] {
            let before = before.unwrap_or_default();
            let missing = actor.check_references(connection, field, kind, &before, &now);
            problems.extend(missing.await?);
        }
        Ok(problems.into_result(())?)
    }

    async fn save_parts(
        &self,
        change: &mut Change<'_>,
        id: i64,
        old: Option<&Self>,
    ) -> Result<(), Error> {
        if old.is_some_and(|old| old.account_id != self.account_id) {
            let rule = Query::select()
                .column(Alias::new("id"))
                .from(Alias::new(Self::KIND.place().table))
                .and_where(Expr::col(Alias::new("id")).eq(id))
                .take();
            mails::forget_validity(change.connection, rule).await?;
        }
        if old.map_or(&[][..], |old| &old.assign_tags) == self.assign_tags {
            return Ok(());
        }
        let delete = Query::delete()
            .from_table(Alias::new(TAGS))
            .and_where(Expr::col(Alias::new("rule_id")).eq(id))
            .take();
        change.connection.execute(&delete).await?;
        if self.assign_tags.is_empty() {
            return Ok(());
        }
        let mut insert = Query::insert()
            .into_table(Alias::new(TAGS))
            .columns(["rule_id", "tag_id"].map(Alias::new))
            .take();
        for tag in &self.assign_tags {
            insert.values_panic([id.into(), (*tag).into()]);
        }
        change.connection.execute(&insert).await?;
        Ok(())
    }
}

impl MailRule {
    /// A new rule before anybody has said anything about it.
    fn usual() -> Self {
        Self {
            id: 0,
            name: String::new(),
            account_id: 0,
            is_enabled: true,
            folder: "INBOX".into(),
            filter_from: None,
            filter_to: None,
            filter_subject: None,
            filter_body: None,
            filter_attachment_filename_include: None,
            filter_attachment_filename_exclude: None,
            maximum_age_days: 30,
            action: 3,
            action_parameter: Some(String::new()),
            assign_title_from: 1,
            assign_correspondent_from: 1,
            assign_correspondent_id: None,
            assign_document_type_id: None,
            assign_owner_from_rule: true,
            position: 0,
            attachment_type: 1,
            consumption_scope: 1,
            pdf_layout: 0,
            stop_processing: false,
            assign_tags: Vec::new(),
        }
    }
}
