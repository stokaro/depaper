//! The objects of an archive, with their rules and permissions. It knows
//! nothing about HTTP.
//!
//! Every function that reads or changes objects takes the acting user. The
//! rules are in the queries, so that a list, its count and its pages agree.
//! `docs/api-resources.md` explains how to add a kind of objects.

mod access;
mod account;
mod account_log;
mod actor;
mod administrator;
mod archive;
mod automatic;
mod backup_key;
mod bundle;
mod configuration;
mod correspondent;
mod custom_field;
mod document;
mod document_type;
mod error;
mod export;
mod group;
mod history;
mod import;
mod label;
mod live;
mod mail_account;
mod mail_rule;
mod mails;
mod matching;
mod media;
mod moves;
mod object;
mod ocr_template;
mod pages;
mod password;
mod pattern;
mod persistence;
mod preferences;
mod profile;
mod protected;
mod queue;
mod random;
mod renewal;
mod restore;
mod right;
mod sanity;
mod saved_view;
mod search;
mod second_factor;
mod secret;
mod session;
mod share_link;
mod sharing;
mod sign_in;
mod statistics;
mod storage_path;
mod system;
mod tag;
mod task;
mod templates;
mod trash;
mod tree;
mod user;
mod work;
mod workflow;

pub use access::Access;
pub use account::{
    CONFIRMATION_LINK, Confirmation, NEW_PASSWORD_LINK, NewAccount, NewPasswordLink, Renewed,
    SignUp, SignUpRules,
};
pub use account_log::{AccountChange, AccountNotice, name_in_log};
pub use actor::Actor;
pub use administrator::{FirstAdministrator, NewAdministrator};
pub use archive::Archive;
pub use automatic::{AutomaticMatching, Trained, Training};
pub use backup_key::{BackupDestination, BackupKey, private_field};
pub use bundle::{BundleInput, BundleStatus, PackedFile, ShareLinkBundle};
pub use configuration::{AiError, Chat, Embeddings, Models};
pub use configuration::{
    CONFIGURATION, ConfigurationInput, ConfigurationSnapshot, Form, InUse, NewLogo, ValueSource,
    has_effect, rejects_all_options, variable,
};
pub use correspondent::Correspondent;
pub use custom_field::{CustomField, CustomFieldInput, DataType};
pub use depaper_database::DatePart;
pub use depaper_database::latest_migration;
pub use depaper_processing::{Error as ProcessingError, Property, has_properties};
pub use depaper_search::{Language, SMALLEST_MEMORY, Within};
pub use depaper_tasks::{Kind as TaskKind, Pulse, Status as TaskStatus, Trigger};
pub use document::{
    Barcode, BulkAction, BulkEdit, BulkInput, CustomValue, Document, DocumentCounts,
    DocumentDetails, DocumentInput, DocumentSelection, DownloadVersion, Duplicate, FieldQuery,
    FieldValue, FileCheck, FileFacts, FileNames, Location, NotOpened, Note, NoteAuthor, NoteFormat,
    NoteInput, OpenedFile, QueryProblem, Related, StoredVersion, Suggestions, Text, TimeOf,
    Version,
};
pub use document_type::DocumentType;
pub use error::{Error, Problem, Problems};
pub use export::{Export, ExportChoices, Exported, PreparedExport, tell_leftovers};
pub use group::{Group, GroupInput};
pub use history::{HistoryActor, HistoryEntry, Pruned};
pub use import::{
    FolderFile, FolderFiles, IMPORT_AREA, Import, ImportScripts, ImportSettings, ImportTarget,
    ImportValues, Imports, Known, Leftover, MOST_WAITING, Offered, PlacesById, PrintedDates,
    Received,
};
pub use label::{Label, LabelInput, LabelSelection, ManyChanged, MatchAlgorithm};
pub use live::{
    Audience, BulkEnd, BulkOperation, ImportProgress, ImportStep, ImportTask, Listener,
    ListenerEnd, LiveMessage, PageFailures,
};
pub use mail_account::provider::{MailGrant, MailProvider, MailTokenSource, MailTokens};
pub use mail_account::{MailAccount, MailAccountInput, MailLogin};
pub use mail_rule::{MailRule, MailRuleInput};
pub use mails::{Actions, Fetch, Mailroom, ProcessedMail, Round};
pub use moves::{Moves, Renamed, Retag, RetagReport, Retagged};
pub use object::{
    Change, Column, Editable, Filter, Found, List, Object, Offsets, Opened, Order, Page, Reading,
    Selection, TextMatch, Written,
};
pub use ocr_template::{OcrPage, OcrSample, OcrTemplate, OcrTemplateInput, OcrValues, OcrZone};
pub use pages::{
    FilePassword, Merge, PageChoice, PageEdit, PageOutput, PageRequest, SourceMode, VersionMerge,
};
pub use password::problem as password_problem;
pub use preferences::Appearance;
pub use profile::{LinkedAccount, Profile, ProfileInput};
pub use protected::{ExportKey, ProtectedFieldError};
pub use renewal::{ReadCounts, Renewals, Unread, WhatAgain};
pub use restore::{
    InterruptedRestores, Restore, RestoreError, Restored, RestoredFile, RestoredFiles,
};
pub use right::{Action, Kind, Right};
pub use sanity::{
    DamagedDocument, Level, OtherProblem, Problem as FileProblem, Sanity, SanityCounts,
    SanityReport,
};
pub use saved_view::{FilterRule, SavedView, SavedViewInput};
pub use search::{
    IndexAction, IndexHealth, Rebuild, SearchHit, SearchIndex, SearchOrder, SearchResult,
    SearchState, SearchStatus, SearchText, name_for_search,
};
pub use secret::Secret;
pub use session::{CodeCheck, LoginClient, LoginMethods, PendingProviderStep, SECOND_STEP};
pub use share_link::{
    LinkDetails, LinkState, LinkTime, LinkedFile, ShareLink, ShareLinkInput, SharedFile, Visited,
};
pub use sharing::{
    Allowed, Grants, GrantsInput, Holders, HoldersInput, Sharing, SharingDetails, SharingInput,
    SharingWay,
};
pub use sign_in::provider::{ProviderIdentity, ProviderRules};
pub use sign_in::{PasswordCheck, PasswordOnly, same_account};
pub use statistics::{Characters, Inbox, Statistics};
pub use storage_path::{StoragePath, StoragePathInput};
pub use system::{
    DAYS_OF_TASKS, FolderHealth, FolderName, Health, LastRun, SystemStatus, SystemWatch,
    TaskNumbers, WaitingImports,
};
pub use tag::{Tag, TagInput};
pub use task::{
    DuplicateOfTask, SeenTasks, TaskChoices, TaskCounts, TaskDetails, TaskRecord, TaskSummary,
    words,
};
pub use time::{Date, Month};
pub use trash::{FilePlace, OldFiles, Trash, TrashOrder, TrashSelection};
pub use user::{NewPassword, User, UserInput, is_username};
pub use work::Works;
pub use workflow::{
    ActionSecrets, InputSecret, RUNNING_PARTS, ReferenceField, ReferenceInput, References,
    RunningParts, Workflow, WorkflowAction, WorkflowActionInput, WorkflowEmail, WorkflowEmailInput,
    WorkflowInput, WorkflowTrigger, WorkflowTriggerInput, WorkflowWebhook, WorkflowWebhookInput,
    run::{
        ScheduledRuns, WebhookContent, WebhookRequest, WebhookResult, WebhookSender, WorkflowRuns,
    },
};

/// Makes a text safe for a line of the log. The queue for background work needs
/// it too, so it is in the crate below both.
pub use depaper_database::{Changes, Trouble, counted, escaped, go_first};

/// The error and its causes for the log. The text of a database error can have
/// a value from a request or from a document.
pub fn reasons(error: &dyn std::error::Error) -> String {
    escaped(causes(error))
}

fn causes(error: &dyn std::error::Error) -> String {
    let chain = std::iter::successors(Some(error), |&error| error.source());
    let texts: Vec<_> = chain.map(ToString::to_string).collect();
    texts.join(": ")
}

/// The current time in microseconds since 1970.
pub(crate) fn now() -> i64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    now.map_or(0, |now| i64::try_from(now.as_micros()).unwrap_or(i64::MAX))
}
