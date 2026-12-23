//! Global permissions: which kinds of objects a user may view, add, change
//! and delete.

use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    View,
    Add,
    Change,
    Delete,
}

impl Action {
    pub const ALL: [Self; 4] = [Self::Add, Self::Change, Self::Delete, Self::View];

    fn name(self) -> &'static str {
        match self {
            Self::View => "view",
            Self::Add => "add",
            Self::Change => "change",
            Self::Delete => "delete",
        }
    }
}

/// The kinds of things that global permissions protect.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Configuration,
    Correspondent,
    CustomField,
    Document,
    DocumentType,
    Group,
    HistoryEntry,
    MailAccount,
    MailRule,
    Note,
    OcrTemplate,
    ProcessedMail,
    SavedView,
    ShareLink,
    ShareLinkBundle,
    StoragePath,
    Tag,
    Task,
    UiSettings,
    User,
    Workflow,
    WorkflowAction,
    WorkflowTrigger,
}

impl Kind {
    /// The name of the kind in the code of a permission.
    pub fn code(self) -> &'static str {
        match self {
            Self::Configuration => "applicationconfiguration",
            Self::Correspondent => "correspondent",
            Self::CustomField => "customfield",
            Self::Document => "document",
            Self::DocumentType => "documenttype",
            Self::Group => "group",
            Self::HistoryEntry => "logentry",
            Self::MailAccount => "mailaccount",
            Self::MailRule => "mailrule",
            Self::Note => "note",
            Self::OcrTemplate => "ocrtemplate",
            Self::ProcessedMail => "processedmail",
            Self::SavedView => "savedview",
            Self::ShareLink => "sharelink",
            Self::ShareLinkBundle => "sharelinkbundle",
            Self::StoragePath => "storagepath",
            Self::Tag => "tag",
            Self::Task => "paperlesstask",
            Self::UiSettings => "uisettings",
            Self::User => "user",
            Self::Workflow => "workflow",
            Self::WorkflowAction => "workflowaction",
            Self::WorkflowTrigger => "workflowtrigger",
        }
    }
}

/// One global permission.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Right {
    To(Action, Kind),
    ViewGlobalStatistics,
    ViewSystemMonitoring,
}

impl Right {
    /// The code in the database and in the API, for example `view_tag`.
    pub fn code(self) -> String {
        match self {
            Self::To(action, kind) => format!("{}_{}", action.name(), kind.code()),
            Self::ViewGlobalStatistics => "view_global_statistics".into(),
            Self::ViewSystemMonitoring => "view_system_monitoring".into(),
        }
    }
}

/// The parts of the reference and their types. Each type has four permissions.
/// Many of them have no effect in Depaper. It stores and returns them, because
/// a client sends the whole list back that it received.
const PARTS: [(&str, &[&str]); 13] = [
    ("account", &["emailaddress", "emailconfirmation"]),
    ("admin", &["logentry"]),
    ("auditlog", &["logentry"]),
    ("auth", &["group", "permission", "user"]),
    ("authtoken", &["token", "tokenproxy"]),
    ("contenttypes", &["contenttype"]),
    (
        "documents",
        &[
            "correspondent",
            "customfield",
            "customfieldinstance",
            "document",
            "documentbarcode",
            "documenttype",
            "note",
            "ocrtemplate",
            "ocrtemplatezone",
            "paperlesstask",
            "savedview",
            "savedviewfilterrule",
            "sharelink",
            "sharelinkbundle",
            "storagepath",
            "tag",
            "uisettings",
            "workflow",
            "workflowaction",
            "workflowactionemail",
            "workflowactionwebhook",
            "workflowrun",
            "workflowtrigger",
        ],
    ),
    (
        "guardian",
        &["groupobjectpermission", "userobjectpermission"],
    ),
    ("mfa", &["authenticator"]),
    ("paperless", &["applicationconfiguration"]),
    (
        "paperless_mail",
        &["mailaccount", "mailrule", "processedmail"],
    ),
    ("sessions", &["session"]),
    (
        "socialaccount",
        &["socialaccount", "socialapp", "socialtoken"],
    ),
];

const SINGLE: [&str; 2] = ["view_global_statistics", "view_system_monitoring"];

/// All permissions of a superuser with their parts, in the order of the lists
/// in the API.
pub(crate) fn all() -> impl Iterator<Item = (&'static str, String)> {
    let codes = PARTS.iter().flat_map(|(part, types)| {
        types.iter().flat_map(move |name| {
            Action::ALL
                .iter()
                .map(move |action| (*part, format!("{}_{name}", action.name())))
        })
    });
    codes.chain(SINGLE.iter().map(|code| ("paperless", (*code).into())))
}

/// The codes that are not a permission of the reference.
pub(crate) fn unknown(codes: &[String]) -> Vec<&String> {
    let known: BTreeSet<String> = all().map(|(_, code)| code).collect();
    codes.iter().filter(|code| !known.contains(*code)).collect()
}

/// The codes in the order of the lists in the API, each one once.
pub(crate) fn in_order(codes: &BTreeSet<String>) -> Vec<String> {
    let mut codes = codes.clone();
    all()
        .map(|(_, code)| code)
        .filter(|code| codes.remove(code))
        .collect()
}

/// The same with the name of the part in front, for example
/// `documents.view_tag`.
pub(crate) fn with_parts(codes: &BTreeSet<String>) -> Vec<String> {
    // Two parts have a `logentry`. The one of the history has an effect.
    all()
        .filter(|(part, code)| *part != "admin" && codes.contains(code))
        .map(|(part, code)| format!("{part}.{code}"))
        .collect()
}

/// `with_parts` for a superuser.
pub(crate) fn all_with_parts() -> Vec<String> {
    all().map(|(part, code)| format!("{part}.{code}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_superuser_has_the_178_permissions_of_the_reference() {
        let all = all_with_parts();
        assert_eq!(all.len(), 178);
        assert_eq!(all.iter().collect::<BTreeSet<_>>().len(), 178);
    }

    #[test]
    fn every_right_of_depaper_is_a_permission_of_the_reference() {
        use Kind::*;
        let kinds = [
            Configuration,
            Correspondent,
            CustomField,
            Document,
            DocumentType,
            Group,
            HistoryEntry,
            MailAccount,
            MailRule,
            Note,
            OcrTemplate,
            ProcessedMail,
            SavedView,
            ShareLink,
            ShareLinkBundle,
            StoragePath,
            Tag,
            Task,
            UiSettings,
            User,
            Workflow,
            WorkflowAction,
            WorkflowTrigger,
        ];
        let rights = kinds
            .iter()
            .flat_map(|kind| Action::ALL.map(|action| Right::To(action, *kind)));
        let codes: Vec<String> = rights
            .chain([Right::ViewGlobalStatistics, Right::ViewSystemMonitoring])
            .map(Right::code)
            .collect();
        assert_eq!(codes.len(), 94);
        assert_eq!(unknown(&codes), Vec::<&String>::new());
    }

    #[test]
    fn a_code_gets_the_name_of_its_part() {
        let codes = ["view_logentry", "view_tag", "view_global_statistics"];
        let codes: BTreeSet<String> = codes.map(String::from).into();
        assert_eq!(
            with_parts(&codes),
            [
                "auditlog.view_logentry",
                "documents.view_tag",
                "paperless.view_global_statistics"
            ]
        );
        assert_eq!(in_order(&codes).len(), 3);
    }
}
