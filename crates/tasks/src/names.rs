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
        /// The import of one file.
        ConsumeFile = "consume_file",
        TrainClassifier = "train_classifier",
        SanityCheck = "sanity_check",
        MailFetch = "mail_fetch",
        LlmIndex = "llm_index",
        EmptyTrash = "empty_trash",
        CheckWorkflows = "check_workflows",
        BulkUpdate = "bulk_update",
        BulkDelete = "bulk_delete",
        BulkRestore = "bulk_restore",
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

impl Kind {
    /// Whether the work reads a file of a user. The file can end the whole server, so
    /// a second attempt works alone.
    pub fn reads_file(self) -> bool {
        matches!(self, Self::ConsumeFile | Self::ReprocessDocument)
    }

    /// Whether the work starts again, some times, after the server ended in the middle
    /// of it. Any other work happens at most once.
    pub fn starts_again(self) -> bool {
        self.reads_file() || self == Self::BuildShareLink
    }

    /// How many places of its own the work has beside the usual ones, if it has any. No
    /// upload waits for it, and it waits for none.
    pub fn own_places(self) -> Option<usize> {
        match self {
            // Both can take many minutes, and have a low priority.
            Self::SanityCheck | Self::TrainClassifier => Some(1),
            // It needs the network and only a little of the computer. The second one can say
            // that the first one works already.
            Self::MailFetch => Some(2),
            // A ZIP file with many documents takes minutes too.
            Self::BuildShareLink => Some(1),
            // A slow model must never occupy the last import worker.
            Self::ApplyAiSuggestions => Some(1),
            _ => None,
        }
    }

    /// Whether the work can take as long as it needs. A mail server can be slow, and there
    /// can be many accounts. Checking an archive or packing a bundle can take hours.
    pub fn has_no_time_limit(self) -> bool {
        matches!(
            self,
            Self::MailFetch | Self::SanityCheck | Self::BuildShareLink
        )
    }

    /// Whether the work reads every file of the archive. Then one runs at a time on all
    /// servers together.
    pub fn reads_all_files(self) -> bool {
        self == Self::SanityCheck
    }

    /// Whether everything else goes first. The document is there already, and there
    /// can be thousands of these tasks. An upload must not wait for them.
    pub fn comes_last(self) -> bool {
        self == Self::ReprocessDocument
    }
}
