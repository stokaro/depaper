//! The keys of the catalogs, with the types of their placeholders.

use std::fmt;

use fluent_bundle::{FluentArgs, FluentValue};

use crate::Language;

/// Names the texts of the catalog. A text with placeholders has their values.
macro_rules! texts {
    ($($id:literal => $text:ident $({ $($value:ident: $kind:ty),+ })?,)+) => {
        /// A text of the catalog in no language yet. There is no way from a
        /// `&str` to this type, so every text has its key:
        ///
        /// ```compile_fail
        /// let text: depaper_texts::Text = "Not found.".into();
        /// ```
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Text {
            $($text $({ $($value: $kind),+ })?,)+
        }

        impl Text {
            pub(crate) fn id(&self) -> &'static str {
                match self {
                    $(Self::$text { .. } => $id,)+
                }
            }

            /// `write` gives the texts inside of this one their language.
            pub(crate) fn values(&self, write: &dyn Fn(&Text) -> String) -> FluentArgs<'_> {
                let mut values = FluentArgs::new();
                match self {
                    $(Self::$text $({ $($value),+ })? => {
                        $($(values.set(stringify!($value), $value.placed(write));)+)?
                    })+
                }
                values
            }
        }

        /// The key of each text, with its placeholders.
        #[cfg(test)]
        pub(crate) const TEXTS: &[(&str, &[&str])] = &[
            $(($id, &[$($(stringify!($value)),+)?]),)+
        ];
    };
}

texts! {
    // The pages.
    "sign-in" => SignIn,
    "sign-in-with" => SignInWith { name: String },
    "link-service" => LinkService { name: String },
    "sign-in-lead" => SignInLead,
    "user-name" => UserName,
    "password" => Password,
    "name-missing" => NameMissing,
    "password-missing" => PasswordMissing,
    "wrong-password" => WrongPassword,
    "too-many-attempts" => TooManyAttempts { minutes: u64 },
    "signed-out" => SignedOut,
    "share-link-missing" => ShareLinkMissing,
    "sign-in-over" => SignInOver,
    "no-account-yet" => NoAccountYet,
    "address-confirmed" => AddressConfirmed,
    "passwords-off" => PasswordsOff,
    "enter-code" => EnterCode,
    "code-lead" => CodeLead { name: String },
    "code" => Code,
    "code-hint" => CodeHint,
    "continue" => Continue,
    "cancel" => Cancel,
    "code-missing" => CodeMissing,
    "wrong-code" => WrongCode,
    "cookie-missing" => CookieMissing,
    "unknown-origin" => UnknownOrigin,
    "to-sign-in" => ToSignIn,
    "other-account" => OtherAccount,
    "inactive" => Inactive,
    "inactive-reason" => InactiveReason,
    "sign-up" => SignUp,
    "sign-up-lead" => SignUpLead,
    "first-account" => FirstAccount,
    "first-account-lead" => FirstAccountLead,
    "create-account" => CreateAccount,
    "sign-up-closed" => SignUpClosed,
    "mail-address" => MailAddress,
    "mail-address-hint" => MailAddressHint,
    "mail-address-missing" => MailAddressMissing,
    "password-hint" => PasswordHint,
    "new-password-missing" => NewPasswordMissing,
    "repeat-password" => RepeatPassword,
    "show-password" => ShowPassword,
    "show-repeated-password" => ShowRepeatedPassword,
    "passwords-differ" => PasswordsDiffer,
    "too-many-forms" => TooManyForms { minutes: u64 },
    "confirm-address" => ConfirmAddress,
    "confirm-address-first" => ConfirmAddressFirst,
    "confirm-address-lead" => ConfirmAddressLead { email: String, name: String },
    "confirm" => Confirm,
    "confirm-address-over" => ConfirmAddressOver,
    "new-password" => NewPassword,
    "new-password-lead" => NewPasswordLead,
    "send-link" => SendLink,
    "link-sent" => LinkSent,
    "link-sent-lead" => LinkSentLead,
    "choose-password" => ChoosePassword,
    "choose-password-lead" => ChoosePasswordLead { name: String },
    "save-password" => SavePassword,
    "password-saved" => PasswordSaved,
    "password-saved-lead" => PasswordSavedLead,
    "link-over" => LinkOver,
    "link-over-lead" => LinkOverLead,
    "ask-for-link" => AskForLink,
    "new-password-closed" => NewPasswordClosed,
    "mail-new-password-subject" => MailNewPasswordSubject,
    "mail-new-password" => MailNewPassword { title: String, link: String },
    "mail-no-account-subject" => MailNoAccountSubject,
    "mail-no-account" => MailNoAccount { title: String },
    "mail-confirm-subject" => MailConfirmSubject,
    "mail-confirm" => MailConfirm { title: String, link: String },
    "mail-address-changed" => MailAddressChanged,
    "mail-password-changed" => MailPasswordChanged,
    "mail-token-created" => MailTokenCreated,
    "mail-second-factor-off" => MailSecondFactorOff,
    "mail-unknown-address" => MailUnknownAddress,
    "mail-account-change" => MailAccountChange { event: String, time: String, address: String },
    "other-service" => OtherService,
    "other-service-off" => OtherServiceOff,
    "other-service-canceled" => OtherServiceCanceled,
    "other-service-failed" => OtherServiceFailed,
    "problem" => Problem,
    "server-busy" => ServerBusy,
    "server-broken" => ServerBroken,
    "form-not-readable" => FormNotReadable,

    // The server and the whole request.
    "not-found" => NotFound,
    "server-problem" => ServerProblem,
    "unknown-host" => UnknownHost,
    "wrong-host" => WrongHost,
    "no-such-file" => NoSuchFile,
    "interface-missing" => InterfaceMissing,
    "impossible-method" => ImpossibleMethod { method: String },
    "answer-formats" => AnswerFormats { formats: String },
    "api-versions" => ApiVersions,
    "release-version" => ReleaseVersion,
    "too-many-requests" => TooManyRequests { seconds: u64 },
    "server-overloaded" => ServerOverloaded,
    "database-away" => DatabaseAway,
    "passwords-busy" => PasswordsBusy,
    "searches-busy" => SearchesBusy,
    "too-many-pages" => TooManyPages { most: usize },
    "too-many-connections" => TooManyConnections,
    "too-slow" => TooSlow { seconds: u64 },

    // Who sends a request.
    "credential-missing" => CredentialMissing,
    "wrong-authorization" => WrongAuthorization,
    "wrong-token" => WrongToken,
    "token-needed" => TokenNeeded,
    "wrong-csrf-token" => WrongCsrfToken,
    "name-or-password-missing" => NameOrPasswordMissing,

    // Rights.
    "permission-needed" => PermissionNeeded { permission: String },
    "staff-needed" => StaffNeeded,
    "object-not-allowed" => ObjectNotAllowed,
    "changed-meanwhile" => ChangedMeanwhile,
    "choice-missing" => ChoiceMissing,
    "document-hidden" => DocumentHidden,
    "history-off" => HistoryOff,
    "tags-of-others" => TagsOfOthers,
    "lower-tags-of-others" => LowerTagsOfOthers,
    "objects-not-allowed" => ObjectsNotAllowed,
    "permission-not-own" => PermissionNotOwn { permission: String },
    "superuser-protected" => SuperuserProtected,
    "ranks-protected" => RanksProtected,
    "group-has-more-rights" => GroupHasMoreRights,
    "user-has-more-rights" => UserHasMoreRights,

    // The content of a request.
    "content-types" => ContentTypes { json: &'static str, form: &'static str, parts: &'static str },
    "content-type-only" => ContentTypeOnly { expected: &'static str },
    "content-too-large" => ContentTooLarge { bytes: usize },
    "content-incomplete" => ContentIncomplete,
    "content-stopped" => ContentStopped,
    "file-name-not-readable" => FileNameNotReadable,
    "content-no-json" => ContentNoJson { line: usize, column: usize },
    "content-no-object" => ContentNoObject,
    "content-no-form" => ContentNoForm,
    "content-no-upload" => ContentNoUpload,
    "fields-too-large" => FieldsTooLarge { bytes: usize },

    // A field with any value.
    "field-required" => FieldRequired,
    "field-unknown" => FieldUnknown,
    "field-null" => FieldNull,
    "field-empty" => FieldEmpty,
    "no-text" => NoText,
    "text-too-long" => TextTooLong { characters: usize },
    "character-zero" => CharacterZero,
    "no-mail-address" => NoMailAddress,
    "no-boolean" => NoBoolean,
    "no-choice" => NoChoice,
    "no-id" => NoId,
    "no-whole-number" => NoWholeNumber,
    "number-out-of-range" => NumberOutOfRange { first: i64, last: i64 },
    "no-time" => NoTime,
    "no-date" => NoDate,
    "no-file" => NoFile,
    "no-json" => NoJson,
    "no-object" => NoObject,
    "no-list" => NoList,

    // Filters and the order of a list.
    "filter-no-boolean" => FilterNoBoolean,
    "filter-no-numbers" => FilterNoNumbers,
    "filter-unknown" => FilterUnknown,
    "filter-empty" => FilterEmpty,
    "filter-wrong-type" => FilterWrongType,
    "too-many-words" => TooManyWords { words: usize },
    "too-many-fields" => TooManyFields { fields: usize },

    // A query for the values of custom fields.
    "no-field-query" => NoFieldQuery,
    "no-logical-word" => NoLogicalWord,
    "no-queries" => NoQueries,
    "query-too-deep" => QueryTooDeep { levels: usize },
    "too-many-conditions" => TooManyConditions { conditions: usize },
    "no-field-of-query" => NoFieldOfQuery,
    "no-operator-of-field" => NoOperatorOfField { kind: &'static str },
    "no-number" => NoNumber,
    "no-date-of-query" => NoDateOfQuery,
    "no-range" => NoRange,
    "too-many-values" => TooManyValues { values: usize },

    // References to other objects.
    "missing-object" => MissingObject { kind: &'static str, id: i64 },
    "repeated-id" => RepeatedId { kind: &'static str },
    "missing-permission" => MissingPermission { permission: String },
    "missing-column" => MissingColumn { column: String },
    "too-many-columns" => TooManyColumns { most: usize },

    // Tags, correspondents and the other labels.
    "name-taken" => NameTaken,
    "mail-account-name-taken" => MailAccountNameTaken,
    "password-of-other-server" => PasswordOfOtherServer,
    "password-unreadable" => PasswordUnreadable,
    "mail-login-refused" => MailLoginRefused,
    "mail-server-failed" => MailServerFailed,
    "mail-server-unwilling" => MailServerUnwilling,
    "mail-server-needs-encryption" => MailServerNeedsEncryption,
    "mail-server-not-trusted" => MailServerNotTrusted,
    "action-without-parameter" => ActionWithoutParameter,
    "workflow-name-taken" => WorkflowNameTaken,
    "consumption-without-filter" => ConsumptionWithoutFilter,
    "email-missing" => EmailMissing,
    "webhook-missing" => WebhookMissing,
    "passwords-missing" => PasswordsMissing,
    "suggestion-fields-missing" => SuggestionFieldsMissing { fields: String },
    "suggestions-without-trigger" => SuggestionsWithoutTrigger,
    "ocr-without-trigger" => OcrWithoutTrigger,
    "secrets-incomplete" => SecretsIncomplete,
    "wrong-headers" => WrongHeaders,
    "wrong-params" => WrongParams,
    "wrong-web-address" => WrongWebAddress,
    "wrong-field-ids" => WrongFieldIds,
    "unknown-mail-color" => UnknownMailColor { colors: String },
    "names-taken" => NamesTaken,
    "ocr-outside-page" => OcrOutsidePage,
    "ocr-duplicate-zone" => OcrDuplicateZone,
    "ocr-field" => OcrField,
    "ocr-zone-page" => OcrZonePage,
    "ocr-format-key" => OcrFormatKey,
    "ocr-formats-too-long" => OcrFormatsTooLong,
    "ocr-date-format" => OcrDateFormat,
    "wrong-expression" => WrongExpression { reason: String },
    "wrong-color" => WrongColor,
    "wrong-template" => WrongTemplate { reason: String },
    "template-outside" => TemplateOutside,
    "own-parent" => OwnParent,
    "parent-below" => ParentBelow,
    "too-many-levels" => TooManyLevels { levels: usize },

    // Accounts and groups.
    "user-name-taken" => UserNameTaken,
    "mail-address-taken" => MailAddressTaken,
    "group-name-taken" => GroupNameTaken,
    "wrong-user-name" => WrongUserName,
    "last-superuser" => LastSuperuser,
    "user-has-objects" => UserHasObjects { objects: Vec<Text> },
    "user-gets-documents" => UserGetsDocuments { count: i64 },
    "owned-objects" => OwnedObjects { kind: &'static str, count: i64 },
    "password-not-saved" => PasswordNotSaved,
    "password-too-short" => PasswordTooShort,
    "password-only-digits" => PasswordOnlyDigits,
    "password-common" => PasswordCommon,
    "password-similar" => PasswordSimilar,
    "second-factor-is-on" => SecondFactorIsOn,
    "wrong-app-secret" => WrongAppSecret,
    "second-factor-protected" => SecondFactorProtected,
    "name-too-long-for-picture" => NameTooLongForPicture,
    "link-unknown" => LinkUnknown,
    "last-way-to-sign-in" => LastWayToSignIn,
    "last-provider" => LastProvider,

    // Custom fields.
    "field-name-taken" => FieldNameTaken,
    "field-type-in-use" => FieldTypeInUse,
    "wrong-currency" => WrongCurrency { setting: &'static str },
    "choices-missing" => ChoicesMissing { setting: &'static str },
    "choice-without-label" => ChoiceWithoutLabel,
    "choice-id-no-text" => ChoiceIdNoText,
    "choice-id-twice" => ChoiceIdTwice { id: String },

    // The application configuration.
    "number-too-small" => NumberTooSmall { first: i64 },
    "no-web-address" => NoWebAddress,
    "model-public-address" => ModelPublicAddress,
    "ocr-base-address" => OcrBaseAddress,
    "ocr-public-address" => OcrPublicAddress,
    "ocr-key-for-service" => OcrKeyForService,
    "ocr-service-changed" => OcrServiceChanged,
    "no-object-with-texts" => NoObjectWithTexts,
    "wrong-recognition-language" => WrongRecognitionLanguage { language: String },
    "wrong-option" => WrongOption { option: String, reason: String },
    "logo-is-no-file" => LogoIsNoFile,
    "file-name-too-long" => FileNameTooLong { characters: usize },
    "no-logo" => NoLogo,
    "logo-too-large" => LogoTooLarge { pixels: u64 },
    "unusable-logo" => UnusableLogo { reason: String },

    // Documents.
    "title-too-long" => TitleTooLong { characters: usize },
    "serial-number-range" => SerialNumberRange { last: i64 },
    "serial-number-taken" => SerialNumberTaken,
    "serial-number-in-trash" => SerialNumberInTrash,
    "custom-field-value" => CustomFieldValue { kind: &'static str, id: i64 },
    "link-to-itself" => LinkToItself,
    "custom-fields-form" => CustomFieldsForm,
    "documents-not-unique" => DocumentsNotUnique,
    "no-quarter-turn" => NoQuarterTurn,
    "pages-missing" => PagesMissing,
    "invalid-page-ranges" => InvalidPageRanges,
    "invalid-page-numbers" => InvalidPageNumbers,
    "explicit-documents-needed" => ExplicitDocumentsNeeded,
    "file-without-pages" => FileWithoutPages { doc: i64 },
    "pages-of-one-document" => PagesOfOneDocument,
    "version-of-one-file" => VersionOfOneFile,
    "no-such-page" => NoSuchPage { page: u64, pages: u64 },
    "metadata-not-selected" => MetadataNotSelected,
    "two-documents-needed" => TwoDocumentsNeeded,
    "root-not-selected" => RootNotSelected,
    "label-for-one-version" => LabelForOneVersion,
    "not-a-main-document" => NotAMainDocument,
    "has-versions" => HasVersions,
    "not-in-trash" => NotInTrash,
    "first-file-stays" => FirstFileStays,
    "documents-or-all" => DocumentsOrAll,
    "objects-or-all" => ObjectsOrAll,
    "objects-not-unique" => ObjectsNotUnique,
    "filters-needed" => FiltersNeeded,
    "permissions-empty" => PermissionsEmpty { name: &'static str },
    "more-than-expected" => MoreThanExpected,
    "expected-only-deleted" => ExpectedOnlyDeleted,
    "too-many-lists" => TooManyLists { most: usize },
    "excluded-without-all" => ExcludedWithoutAll,
    "expected-without-all" => ExpectedWithoutAll,
    "other-count" => OtherCount { expected: i64, found: i64 },
    "parameter-missing" => ParameterMissing { method: &'static str, name: &'static str },
    "permissions-or-owner" => PermissionsOrOwner,
    "fields-to-add-wrong" => FieldsToAddWrong,
    "workflow-not-by-hand" => WorkflowNotByHand,
    "too-many-rows" => TooManyRows { count: usize, most: usize },
    "too-many-new-files" => TooManyNewFiles { count: usize, most: usize },
    "too-long-for-all" => TooLongForAll { size: usize, most: usize },
    "stored-file-missing" => StoredFileMissing,
    "stored-file-unreadable" => StoredFileUnreadable,
    "no-stored-file" => NoStoredFile,
    "too-many-downloads" => TooManyDownloads { most: u64 },
    "downloads-busy" => DownloadsBusy,
    "download-failed" => DownloadFailed,
    "missing-files" => MissingFiles,
    "missing-file" => MissingFile { document: i64, name: String },
    "document-twice" => DocumentTwice { id: i64 },
    "bundle-in-work" => BundleInWork,
    "shared-file-not-ready" => SharedFileNotReady,
    "no-shared-file" => NoSharedFile,
    "file-part-outside" => FilePartOutside { bytes: u64 },

    // Documents in a mail.
    "mail-sent" => MailSent,
    "mail-not-sent" => MailNotSent,
    "mail-too-large" => MailTooLarge { megabytes: u64 },
    "no-documents" => NoDocuments,
    "too-many-for-mail" => TooManyForMail { most: usize },
    "no-mail-addresses" => NoMailAddresses { address: String },
    "too-many-mail-addresses" => TooManyMailAddresses { most: usize },

    // Uploads.
    "one-file-only" => OneFileOnly,
    "wrong-upload-key" => WrongUploadKey { header: &'static str, characters: usize },
    "upload-key-used" => UploadKeyUsed,
    "file-too-large" => FileTooLarge { bytes: u64 },
    "other-file-size" => OtherFileSize { bytes: u64, expected: u64 },
    "impossible-file-type" => ImpossibleFileType { media_type: String },
    "office-needs-password" => OfficeNeedsPassword,
    "missing-letters" => MissingLetters { count: u64, names: String },
    "missing-pictures" => MissingPictures { count: u64, names: String },
    "damaged-pages" => DamagedPages { count: u64, names: String },
    "missing-last-pages" => MissingLastPages,
    "pictures-on-servers" => PicturesOnServers { count: u64 },
    "missing-slides" => MissingSlides { count: u64 },
    "missing-deleted-text" => MissingDeletedText,
    "missing-comments" => MissingComments,
    "missing-text-boxes" => MissingTextBoxes,
    "missing-words" => MissingWords { count: u64, names: String },
    "missing-inserted-files" => MissingInsertedFiles { count: u64 },
    "missing-results" => MissingResults { count: u64 },
    "old-results" => OldResults { count: u64 },
    "empty-results" => EmptyResults { count: u64 },
    "missing-sheets" => MissingSheets { count: u64 },
    "missing-cells" => MissingCells { count: u64 },
    "chart-cell-limit" => ChartCellLimit,
    "missing-controls" => MissingControls,
    "missing-header-pictures" => MissingHeaderPictures,
    "missing-charts" => MissingCharts { count: u64 },
    "missing-shapes" => MissingShapes { count: u64 },
    "missing-list-numbers" => MissingListNumbers { count: u64 },
    "missing-rules" => MissingRules,
    "missing-macros" => MissingMacros,
    "missing-objects" => MissingObjects { count: u64 },
    "simple-formulas" => SimpleFormulas { count: u64 },
    "empty-fields" => EmptyFields { count: u64 },
    "missing-parts" => MissingParts { count: u64 },
    "missing-mail-parts" => MissingMailParts { count: u64 },
    "unknown-charsets" => UnknownCharsets { count: u64, names: String },
    "ends-too-early" => EndsTooEarly,
    "damaged-pdf" => DamagedPdf,
    "unreadable-pages" => UnreadablePages { said: u64, found: u64 },
    "missing-not-known" => MissingNotKnown,
    "missing-other" => MissingOther,
    "missing-workflows" => MissingWorkflows { count: u64 },
    "only-text-comments" => OnlyTextComments,
    "only-text-notes" => OnlyTextNotes,
    "only-text-hidden-slides" => OnlyTextHiddenSlides,
    "only-text-hidden-sheets" => OnlyTextHiddenSheets,
    "only-text-tables" => OnlyTextTables,
    "covered-parts" => CoveredParts,
    "only-text-last-pages" => OnlyTextLastPages { most: u64 },
    "only-text-words" => OnlyTextWords { count: u64, names: String },
    "only-pages-words" => OnlyPagesWords { count: u64, names: String },
    "empty-file" => EmptyFile,
    "unusable-file" => UnusableFile { reason: String },
    "too-many-imports" => TooManyImports,
    "disk-full" => DiskFull,
    "disk-full-for-change" => DiskFullForChange,
    "text-too-long-for-database" => TextTooLongForDatabase { bytes: u64 },

    // Tasks.
    "tasks-or-all" => TasksOrAll,
    "filters-without-all" => FiltersWithoutAll,
    "tasks-not-unique" => TasksNotUnique,
    "job-needs-superuser" => JobNeedsSuperuser,
    "workflow-mail-admin" => WorkflowMailAdmin,
    "workflow-webhook-admin" => WorkflowWebhookAdmin,
    "job-not-by-hand" => JobNotByHand,
    "job-planned" => JobPlanned,

    // The log files.
    "log-unreadable" => LogUnreadable,

    // The search.
    "two-searches" => TwoSearches,
    "invalid-similarity-source" => InvalidSimilaritySource,
    "mixed-similarity-search" => MixedSimilaritySearch,
    "search-term-missing" => SearchTermMissing,
    "search-query-short" => SearchQueryShort,
    "search-too-long" => SearchTooLong { characters: usize },
    "search-too-slow" => SearchTooSlow,
    "index-checked" => IndexChecked,
    "index-incomplete" => IndexIncomplete,
    "index-broken" => IndexBroken,
    "index-behind" => IndexBehind,
    "query-brackets" => QueryBrackets { brackets: usize },
    "query-range-open" => QueryRangeOpen { field: String, range: String },
    "query-no-range" => QueryNoRange { field: String, text: String },
    "query-range-of-text" => QueryRangeOfText { field: String, range: String },
    "query-wildcard" => QueryWildcard { field: String, text: String },
    "query-number-too-large" => QueryNumberTooLarge { field: String, text: String },
    "query-no-number" => QueryNoNumber { field: String, text: String },
    "query-no-date" => QueryNoDate { field: String, text: String },
    "query-quotes-missing" => QueryQuotesMissing { field: String, text: String },
    "query-year-missing" => QueryYearMissing { field: String, text: String, year: String, end: String },

    // The status of the system.
    "status-database-silent" => StatusDatabaseSilent,
    "status-database-fails" => StatusDatabaseFails,
    "status-not-known" => StatusNotKnown,
    "ai-disabled" => AiDisabled,
    "chat-no-content" => ChatNoContent,
    "chat-failed" => ChatFailed,
    "ai-settings" => AiSettings,
    "ai-service-failed" => AiServiceFailed,
    "ai-service-timeout" => AiServiceTimeout,
    "status-no-ai" => StatusNoAi,
    "status-model-waiting" => StatusModelWaiting,
    "status-model-failed" => StatusModelFailed,
    "status-no-index" => StatusNoIndex,
    "status-no-schedule" => StatusNoSchedule,
    "status-job-off" => StatusJobOff,
    "status-programs-silent" => StatusProgramsSilent,
    "status-index-silent" => StatusIndexSilent,
    "status-index-compared" => StatusIndexCompared,
    "status-index-behind" => StatusIndexBehind { left: u64, all: u64 },
    "status-index-fails" => StatusIndexFails,
    "status-no-queue" => StatusNoQueue,
    "status-queue-fails" => StatusQueueFails,
    "status-queue-lock-lost" => StatusQueueLockLost,
    "status-queue-silent" => StatusQueueSilent,
    "status-no-training" => StatusNoTraining,
    "status-training-failed" => StatusTrainingFailed { task: String },
    "status-no-file-check" => StatusNoFileCheck,
    "status-file-check-failed" => StatusFileCheckFailed { task: String },
    "status-file-check-errors" => StatusFileCheckErrors { documents: u64, task: String },
    "status-file-check-warnings" => StatusFileCheckWarnings { problems: u64, task: String },
    "status-no-mail-fetch" => StatusNoMailFetch,
    "status-mail-fetch-failed" => StatusMailFetchFailed { task: String },
    "status-no-mailbox" => StatusNoMailbox { accounts: u64, task: String },
    "status-mailboxes-fail" => StatusMailboxesFail { failed: u64, accounts: u64, task: String },
    "status-imports-wait" => StatusImportsWait,
    "status-consumption-away" => StatusConsumptionAway,
    "status-folder-silent" => StatusFolderSilent,
    "status-folder-gone" => StatusFolderGone,
    "status-folder-read-only" => StatusFolderReadOnly,
    "status-folder-keeps-files" => StatusFolderKeepsFiles,
    "status-folder-full" => StatusFolderFull { megabytes: u64 },
    "status-folder-little" => StatusFolderLittle { megabytes: u64 },
    "status-program-missing" => StatusProgramMissing { program: &'static str },

    // The parts of a list inside of a text.
    "list" => List { list: String, next: String },
}

/// The English text, for the log and for commands on the console.
impl fmt::Display for Text {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&Language::english().plain_text(self))
    }
}

/// What can stand in the place of a placeholder.
trait Value {
    fn placed(&self, write: &dyn Fn(&Text) -> String) -> FluentValue<'_>;
}

impl Value for String {
    fn placed(&self, _: &dyn Fn(&Text) -> String) -> FluentValue<'_> {
        self.as_str().into()
    }
}

impl Value for &'static str {
    fn placed(&self, _: &dyn Fn(&Text) -> String) -> FluentValue<'_> {
        (*self).into()
    }
}

/// Fluent knows whole numbers only up to this one exactly.
const LARGEST: u128 = 1 << 53;

macro_rules! numbers {
    ($($number:ty),+) => {
        $(impl Value for $number {
            /// A number chooses the plural form. A larger one stays exact as a
            /// text.
            fn placed(&self, _: &dyn Fn(&Text) -> String) -> FluentValue<'_> {
                match (*self as i128).unsigned_abs() <= LARGEST {
                    true => self.into(),
                    false => self.to_string().into(),
                }
            }
        })+
    };
}

numbers!(i64, u64, usize);

/// The texts one after the other, as the language writes a list.
impl Value for Vec<Text> {
    fn placed(&self, write: &dyn Fn(&Text) -> String) -> FluentValue<'_> {
        let mut texts = self.iter().map(write);
        let first = texts.next().unwrap_or_default();
        let list = texts.fold(first, |list, next| write(&Text::List { list, next }));
        list.into()
    }
}
