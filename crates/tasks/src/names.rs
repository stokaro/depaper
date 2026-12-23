//! Values that clients know by their names. The database has the same names.

macro_rules! names {
    ($($(#[$about:meta])* pub enum $type:ident { $($(#[$note:meta])* $value:ident = $name:literal,)* })*) => {$(
        $(#[$about])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum $type { $($(#[$note])* $value,)* }

        impl $type {
            pub const ALL: &'static [Self] = &[$(Self::$value),*];

            pub const fn name(self) -> &'static str {
                match self { $(Self::$value => $name,)* }
            }

            pub fn from_name(name: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|value| value.name() == name)
            }
        }

        impl TryFrom<String> for $type {
            type Error = String;

            fn try_from(name: String) -> Result<Self, String> {
                Self::from_name(&name).ok_or_else(|| format!("unknown name {name:?}"))
            }
        }
    )*};
}

names! {
    /// What a task does.
    pub enum Kind {
        /// The import of one file. It starts again when the server ended.
        ConsumeFile = "consume_file",
        TrainClassifier = "train_classifier",
        SanityCheck = "sanity_check",
        MailFetch = "mail_fetch",
        LlmIndex = "llm_index",
        EmptyTrash = "empty_trash",
        CheckWorkflows = "check_workflows",
        BulkUpdate = "bulk_update",
        BulkDelete = "bulk_delete",
        ReprocessDocument = "reprocess_document",
        BuildShareLink = "build_share_link",
        ApplyAiSuggestions = "apply_ai_suggestions",
        /// No record has it.
        IndexOptimize = "index_optimize",
    }

    /// What started a task.
    pub enum Trigger {
        Scheduled = "scheduled",
        /// An upload in the browser.
        WebUi = "web_ui",
        ApiUpload = "api_upload",
        FolderConsume = "folder_consume",
        EmailConsume = "email_consume",
        /// The server itself.
        System = "system",
        /// A user, or not known.
        Manual = "manual",
    }

    pub enum Status {
        /// It waits.
        Pending = "pending",
        /// It runs.
        Started = "started",
        Success = "success",
        /// It ended with an error.
        Failure = "failure",
        /// It was dropped or stopped before it was done.
        Revoked = "revoked",
    }
}
