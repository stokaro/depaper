//! Where the values come from, and which source wins.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::io::{self, ErrorKind};
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};

use crate::INSTALLATION;
use crate::file;
use crate::hidden::Hidden;
use crate::names::{self, State};
use crate::value::{Refusal, SecretKey, Value};

/// The values of one source, by name.
type Source = BTreeMap<String, Text>;

/// Root uses these at the start of the container. Others can write to the
/// configuration file, and must not get the rights of root with it.
const ONLY_ENVIRONMENT: [&str; 3] = ["DEPAPER_CONTAINER", "USERMAP_UID", "USERMAP_GID"];

const SECRET_KEY: &str = "PAPERLESS_SECRET_KEY";

/// The end of a message about a file that the user of the server cannot read.
const FOR_ROOT_ALONE: &str = "; the user of the server reads the configuration file and the files \
     that it names, and root does not, because others may be able to change them: give this file \
     to the user in USERMAP_UID, or name it in the environment of the container";

#[derive(Clone, Debug)]
struct Text {
    value: OsString,
    /// The content of a secret file never appears in a message, even when the
    /// setting itself is not a secret.
    secret: bool,
}

/// Only the five model settings that an administrator can preview offline.
/// An address may have embedded credentials. Never include a value in Debug.
#[derive(Clone)]
pub struct ModelDefaults(BTreeMap<&'static str, Option<serde_json::Value>>);

impl std::fmt::Debug for ModelDefaults {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModelDefaults").finish_non_exhaustive()
    }
}

impl ModelDefaults {
    /// The fallback for an unset application field, or the field name if the
    /// value came from a secret file and must stay out of the preview.
    ///
    /// # Errors
    ///
    /// A secret file supplies this setting.
    pub fn preview(&self, field: &str) -> Result<&serde_json::Value, &'static str> {
        match self.0.get_key_value(field) {
            None => Ok(&serde_json::Value::Null),
            Some((name, value)) => value.as_ref().ok_or(*name),
        }
    }
}

/// The values from all sources, and what a user has to know about them.
#[derive(Clone, Debug, Default)]
pub(crate) struct Values {
    /// The folder of the program, if it is the one of a Linux package. Relative
    /// paths begin here, and otherwise in the working directory. In the container,
    /// this is always the same one.
    pub program: Option<PathBuf>,
    values: Source,
    /// Why root did not read a secret file, by the variable that names it.
    refused: BTreeMap<String, (String, ErrorKind)>,
    /// The variables that name a secret file. They are not in `values` anymore.
    files: BTreeSet<String>,
    pub unread: Vec<Unread>,
    pub hidden: Hidden,
    pub problems: Vec<String>,
    pub warnings: Vec<String>,
    /// The variables with a value that is wrong and still no reason to stop.
    pub without_effect: Vec<String>,
    pub notes: Vec<String>,
}

impl Values {
    /// The variables of the environment. This opens no file.
    pub fn new(environment: impl IntoIterator<Item = (OsString, OsString)>) -> Self {
        let mut values = Self::default();
        for (name, value) in environment {
            // No setting has a name that is not valid UTF-8.
            if let Ok(name) = name.into_string() {
                values.values.insert(
                    name,
                    Text {
                        value,
                        secret: false,
                    },
                );
            }
        }
        values
    }

    /// The folder with `data`, `media` and the other usual folders.
    pub fn home(&self) -> PathBuf {
        let program = self.program.as_deref();
        let home = program.and_then(Path::parent);
        home.unwrap_or(Path::new(INSTALLATION)).into()
    }

    /// A path that is not absolute begins in the folder of the program, if there is
    /// one. See `program`.
    fn beginning_in_program(&self, path: &OsStr) -> PathBuf {
        match &self.program {
            Some(folder) => folder.join(path),
            None => path.into(),
        }
    }

    /// Reads the secret files that the environment names. What `read` refuses
    /// stays for `read_files`.
    pub fn read_secret_files(&mut self, read: impl Fn(&Path) -> io::Result<Vec<u8>>) {
        drop_unnamed_files(&mut self.values, &mut self.warnings);
        for file in secret_files(&self.values) {
            self.files.insert(file.variable.clone());
            match read(&self.beginning_in_program(&self.values[&file.variable].value)) {
                Ok(content) => file.fill(&mut self.values, content, &mut self.warnings),
                Err(error) => {
                    let reason = (error.to_string(), error.kind());
                    self.refused.insert(file.variable, reason);
                }
            }
        }
    }

    pub fn secret_values(&self) -> Vec<(String, OsString)> {
        let secret = self.values.iter().filter(|(_, text)| text.secret);
        secret
            .map(|(name, text)| (name.clone(), text.value.clone()))
            .collect()
    }

    /// Reads the first configuration file that exists, and all secret files.
    /// `files` are the usual places of the configuration file. `was_root` says
    /// that the program has given up root.
    pub fn read_files(&mut self, files: &[PathBuf], was_root: bool) {
        drop_unnamed_files(&mut self.values, &mut self.warnings);
        for file in secret_files(&self.values) {
            self.files.insert(file.variable.clone());
            let path = self.beginning_in_program(&self.values[&file.variable].value);
            match std::fs::read(path) {
                Ok(content) => file.fill(&mut self.values, content, &mut self.warnings),
                Err(error) => {
                    let SecretFile { variable, name } = file;
                    self.values.remove(&variable);
                    let mut unread = Unread::new(variable, name, &error);
                    if let Some(reason) = self.refused.remove(&unread.variable) {
                        (unread.reason, unread.kind) = reason;
                    }
                    self.unread.push(unread);
                }
            }
        }
        if let Some(path) = self.configuration_file(files) {
            self.read_file(&path, was_root);
        }
    }

    /// Stops the start for each secret file that cannot be read, unless the
    /// setting has no effect. `unused` are such settings.
    pub fn report_unread(&mut self, unused: &[&str]) {
        for file in &self.unread {
            let is_set = self.values.contains_key(file.name);
            if is_set || !file.is_needed() || unused.contains(&file.name) {
                self.warnings.push(file.without_effect());
            } else if matches!(
                file.name,
                "PAPERLESS_AI_LLM_ENDPOINT"
                    | "PAPERLESS_AI_LLM_API_KEY"
                    | "PAPERLESS_AI_LLM_EMBEDDING_ENDPOINT"
                    | "PAPERLESS_AI_LLM_EMBEDDING_API_KEY"
            ) {
                // A saved endpoint can take precedence. LanguageModel keeps
                // the error for every use that needs the environment.
                self.warnings.push(format!(
                    "{}. This model needs a saved {}.",
                    file.without_effect(),
                    if file.name.ends_with("_ENDPOINT") {
                        "address"
                    } else {
                        "key"
                    }
                ));
            } else if file.name != SECRET_KEY {
                self.problems.push(file.explain());
            }
        }
    }

    /// Whether the setting is in a file that cannot be read, and nowhere else.
    pub fn is_unread(&self, name: &str) -> bool {
        self.unread(name).is_some()
    }

    fn unread(&self, name: &str) -> Option<&Unread> {
        let mut unread = self.unread.iter();
        unread.find(|file| file.name == name && !self.values.contains_key(name))
    }

    /// The secret key, or why there is none. A command that does not need it
    /// goes on without it.
    pub fn secret_key(&mut self) -> Result<SecretKey, String> {
        let missing = || match self.unread(SECRET_KEY) {
            Some(file) => file.explain(),
            None => format!(
                "{SECRET_KEY} is not set; set it to a long random text that nobody else knows, \
                 for example the output of `openssl rand -hex 32`"
            ),
        };
        let missing = missing();
        self.get(SECRET_KEY).ok_or(missing)
    }

    /// Remembers a part of a value, if the value comes from a secret file.
    pub fn hide(&mut self, name: &str, part: &str) {
        if self.values.get(name).is_some_and(|text| text.secret) {
            self.hidden.add(name, part);
        }
    }

    fn configuration_file(&mut self, files: &[PathBuf]) -> Option<PathBuf> {
        // An error means that something is there, and `read_file` reports it.
        let exists = |path: &Path| path.try_exists().unwrap_or(true);
        let name = "PAPERLESS_CONFIGURATION_PATH";
        if let Some(path) = self.values.get(name).filter(|path| !path.value.is_empty()) {
            let path = PathBuf::from(&path.value);
            if exists(&path) {
                return Some(path);
            }
            self.warnings.push(format!(
                "{name} names a file that does not exist, so Depaper looks at the usual places"
            ));
        }
        files.iter().find(|path| exists(path)).cloned()
    }

    fn read_file(&mut self, path: &Path, was_root: bool) {
        let shown = path.display();
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            // A container runtime creates a directory when the file that it
            // has to provide is missing on the host.
            Err(error) if error.kind() == ErrorKind::IsADirectory => {
                let warning =
                    format!("the configuration file {shown} is a directory, it is not used");
                self.warnings.push(warning);
                return;
            }
            Err(error) => {
                let mut problem = format!("the configuration file {shown} cannot be read: {error}");
                if was_root {
                    problem.push_str(FOR_ROOT_ALONE);
                }
                self.problems.push(problem);
                return;
            }
        };
        self.notes.push(format!("reading settings from {shown}"));
        let content = file::parse(&bytes, |name| Some(self.values.get(name)?.value.clone()));
        if !content.wrong_lines.is_empty() {
            let lines: Vec<_> = content.wrong_lines.iter().map(usize::to_string).collect();
            self.warnings.push(format!(
                "these lines of {shown} do not have the form NAME=value and are not used: {}",
                lines.join(", ")
            ));
        }
        let mut source = Source::new();
        for file::Assignment { name, value } in content.assignments {
            source.insert(
                name,
                Text {
                    value,
                    secret: false,
                },
            );
        }
        drop_unnamed_files(&mut source, &mut self.warnings);
        for file in secret_files(&source) {
            let SecretFile { variable, .. } = &file;
            self.files.insert(variable.clone());
            let path = self.beginning_in_program(&source[variable].value);
            match std::fs::read(&path) {
                Ok(content) => file.fill(&mut source, content, &mut self.warnings),
                // Something is there, so the path is no password.
                Err(error) if was_root && error.kind() == ErrorKind::PermissionDenied => {
                    self.problems.push(format!(
                        "the configuration file {shown} names the file {path:?} in {variable}, \
                         and it cannot be read: {error}{FOR_ROOT_ALONE}"
                    ));
                }
                Err(error) => {
                    let unread = Unread::new(variable.clone(), file.name, &error);
                    self.unread.push(unread);
                }
            }
            source.remove(&file.variable);
        }
        for (name, text) in source {
            if ONLY_ENVIRONMENT.contains(&name.as_str()) {
                self.warnings.push(format!(
                    "{name} has no effect in the configuration file {shown}, set it in the \
                     environment of the container"
                ));
                continue;
            }
            self.values.entry(name).or_insert(text);
        }
    }

    /// Checks the values that have no field in `Settings`, and tells the user
    /// about names without an effect.
    pub fn check_names(&mut self) {
        let mut unknown = Vec::new();
        let mut read_cache = Vec::new();
        let (mut of_broker, mut of_converter, mut not_needed) = (vec![], vec![], vec![]);
        for (name, text) in &self.values {
            let Some(setting) = names::find(name) else {
                if name.starts_with("PAPERLESS_") && !names::is_from_kubernetes(name) {
                    unknown.push(name.as_str());
                }
                continue;
            };
            match setting.state {
                State::Used => {}
                State::NotNeeded => not_needed.push(setting.name),
                State::OfBroker => of_broker.push(setting.name),
                State::OfConverter => of_converter.push(setting.name),
                State::OfReadCache => read_cache.push(setting.name),
                State::Replaced(advice) => {
                    self.warnings
                        .push(format!("{name} has no effect, {advice}"));
                }
            }
            match text.value.to_str() {
                Some(value) => {
                    if let Err(refusal) = setting.check(value) {
                        self.problems.push(problem(name, text, refusal));
                    }
                }
                None => {
                    let problem = format!("{name} contains bytes that are not valid UTF-8");
                    self.problems.push(problem);
                }
            }
        }
        if !unknown.is_empty() {
            self.warnings.push(format!(
                "Depaper does not know these settings and does not use them, look for a spelling \
                 mistake: {}",
                unknown.join(", ")
            ));
        }
        if !of_broker.is_empty() {
            self.notes.push(format!(
                "Depaper works without a message broker and connects to none, so these settings \
                 have no effect: {}; if no other program uses the broker, you can remove its \
                 service and the settings",
                of_broker.join(", ")
            ));
        }
        if !of_converter.is_empty() {
            self.notes.push(format!(
                "Depaper reads office files itself and connects to neither Tika nor Gotenberg, so \
                 these settings have no effect: {}; if no other program uses the two services, you \
                 can remove them and the settings",
                of_converter.join(", ")
            ));
        }
        if !read_cache.is_empty() {
            self.notes.push(format!(
                "Depaper has no database read cache. These settings have no effect: {}",
                read_cache.join(", ")
            ));
        }
        if !not_needed.is_empty() {
            self.notes.push(format!(
                "Depaper does not need these settings, you can remove them: {}",
                not_needed.join(", ")
            ));
        }
    }

    /// The value of a setting, or nothing when it is not set. A wrong value
    /// becomes a problem, and the server does not start.
    pub fn get<T: Value>(&mut self, name: &'static str) -> Option<T> {
        debug_assert!(names::find(name).is_some(), "{name} is not in names.rs");
        let text = self.values.get(name)?;
        if T::EMPTY_IS_UNSET && text.value.is_empty() {
            return None;
        }
        // `check_names` reports a value that is not valid UTF-8.
        let value = text.value.to_str()?;
        let completed = self.completed::<T>(value);
        let value = completed.as_deref().unwrap_or(value);
        if text.secret {
            for shown in T::shown(value) {
                self.hidden.add(name, &shown);
            }
        }
        match T::parse(value) {
            Ok(value) => Some(value),
            Err(refusal) => {
                self.problems.push(problem(name, text, refusal));
                None
            }
        }
    }

    /// The value with an absolute path, if it is a relative one of a Linux package.
    fn completed<T: Value>(&self, value: &str) -> Option<String> {
        T::beginning_in(self.program.as_deref()?, value)
    }

    /// The same for a setting with values that are wrong and still no reason to
    /// stop, because the reference starts with them. `usable` returns nothing for
    /// such a value, and the log says that it must be `what`.
    pub fn get_usable<T: Value, R>(
        &mut self,
        name: &'static str,
        what: &str,
        usable: impl FnOnce(T) -> Option<R>,
    ) -> Option<R> {
        let result = usable(self.get(name)?);
        if result.is_none() {
            let warning = format!("{name} has no effect, because it must be {what}");
            self.warnings.push(warning);
            self.without_effect.push(name.into());
        }
        result
    }

    /// The same for a setting where an empty text means that it is not set,
    /// although the type accepts one.
    pub fn get_filled<T: Value>(&mut self, name: &'static str) -> Option<T> {
        if self.is_filled(name) {
            self.get(name)
        } else {
            None
        }
    }

    /// The same with a default in the syntax of the setting.
    pub fn get_or<T: Value>(&mut self, name: &'static str, default: &str) -> T {
        let value = self.get(name).or_else(|| T::parse(default).ok());
        value.expect("a default value is correct")
    }

    /// The value of a part of a setting. `part` is its name in messages.
    pub fn parse_part<T: Value>(&mut self, name: &str, part: &str, value: &str) -> Option<T> {
        let completed = self.completed::<T>(value);
        let value = completed.as_deref().unwrap_or(value);
        for shown in T::shown(value) {
            self.hide(name, &shown);
        }
        T::parse(value)
            .map_err(|refusal| {
                let text = Text {
                    value: value.into(),
                    secret: self.values.get(name).is_some_and(|text| text.secret),
                };
                let name = format!("{part} in {name}");
                self.problems.push(problem(&name, &text, refusal));
            })
            .ok()
    }

    /// The names of all variables of paperless-ngx that are set, also those that
    /// Depaper does not know.
    pub fn variables(&self) -> Vec<String> {
        let names: BTreeSet<_> = self.values.keys().chain(&self.files).collect();
        let names = names.into_iter();
        names
            .filter(|name| name.starts_with("PAPERLESS_"))
            .cloned()
            .collect()
    }

    /// Validation stays in `check_names`.
    pub fn model_defaults(&self) -> ModelDefaults {
        let mut settings = BTreeMap::new();
        for (field, name) in [
            ("ai_enabled", "PAPERLESS_AI_ENABLED"),
            ("llm_backend", "PAPERLESS_AI_LLM_BACKEND"),
            ("llm_endpoint", "PAPERLESS_AI_LLM_ENDPOINT"),
            (
                "llm_embedding_backend",
                "PAPERLESS_AI_LLM_EMBEDDING_BACKEND",
            ),
            (
                "llm_embedding_endpoint",
                "PAPERLESS_AI_LLM_EMBEDDING_ENDPOINT",
            ),
        ] {
            if self.is_unread(name) || self.values.get(name).is_some_and(|text| text.secret) {
                settings.insert(field, None);
            } else if let Some(value) = self
                .values
                .get(name)
                .and_then(|text| text.value.to_str())
                .filter(|value| !value.trim().is_empty())
            {
                let value = if field == "ai_enabled" {
                    serde_json::Value::Bool(bool::parse(value).unwrap_or(false))
                } else {
                    serde_json::Value::String(value.to_owned())
                };
                settings.insert(field, Some(value));
            }
        }
        ModelDefaults(settings)
    }

    pub fn is_set(&self, name: &str) -> bool {
        self.values.contains_key(name)
    }

    pub fn is_filled(&self, name: &str) -> bool {
        let text = self.values.get(name);
        text.is_some_and(|text| !text.value.is_empty())
    }

    /// Stops the start for an empty setting whose default would do harm.
    pub fn refuse_empty(&mut self, name: &str, default: &str) {
        if self.is_set(name) && !self.is_filled(name) {
            self.problems.push(is_empty(name, default));
        }
    }
}

/// `default` is what counts without the setting.
pub(crate) fn is_empty(name: &str, default: &str) -> String {
    format!("{name} is empty; set it, or remove it to use {default}")
}

fn problem(name: &str, text: &Text, refusal: Refusal) -> String {
    match refusal {
        Refusal::Expected(what) if text.secret => format!("{name} must be {what}"),
        Refusal::Expected(what) => format!("{name} is {:?}, but it must be {what}", text.value),
        Refusal::Hidden(reason) => format!("{name} {reason}"),
    }
}

/// A variable `PAPERLESS_<NAME>_FILE` or `DEPAPER_<NAME>_FILE`. The content of the file goes into
/// `PAPERLESS_<NAME>`.
struct SecretFile {
    variable: String,
    name: &'static str,
}

/// A secret file that cannot be read. The path is not here: it is the password
/// itself when the user has mistaken one variable for the other.
#[derive(Clone, Debug)]
pub(crate) struct Unread {
    pub variable: String,
    name: &'static str,
    reason: String,
    kind: ErrorKind,
}

impl Unread {
    fn new(variable: String, name: &'static str, error: &io::Error) -> Self {
        Self {
            variable,
            name,
            reason: error.to_string(),
            kind: error.kind(),
        }
    }

    fn explain(&self) -> String {
        let Self {
            variable,
            name,
            reason,
            kind,
        } = self;
        let advice = match kind {
            // There is no default.
            ErrorKind::NotFound if *name == SECRET_KEY => {
                format!("correct the path, or set {name} to the key itself")
            }
            ErrorKind::NotFound => {
                format!("correct the path, or remove the variable to use the default of {name}")
            }
            ErrorKind::PermissionDenied => {
                "give the user that runs Depaper the right to read it".into()
            }
            _ => "correct it".into(),
        };
        format!("{variable} names no file that Depaper can read: {reason}; {advice}")
    }

    /// Whether the start must not go on with the default. That could be another
    /// archive or less protection. Without the values of the first
    /// administrator, nobody is created, and people remove such a file later.
    fn is_needed(&self) -> bool {
        let state = names::find(self.name).map(|setting| setting.state);
        state == Some(State::Used) && !self.name.starts_with("PAPERLESS_ADMIN_")
    }

    pub fn without_effect(&self) -> String {
        format!(
            "{} has no effect, because the file cannot be read: {}",
            self.variable, self.reason
        )
    }
}

/// An empty variable is one without a value in a compose file, and names no file.
fn drop_unnamed_files(source: &mut Source, warnings: &mut Vec<String>) {
    for SecretFile { variable, .. } in secret_files(source) {
        if source[&variable].value.is_empty() {
            source.remove(&variable);
            warnings.push(format!("{variable} is empty, so it counts as not set"));
        }
    }
}

/// Settings that end in `_FILE` themselves name no secret file. They are in the
/// list of names.
fn secret_files(source: &Source) -> Vec<SecretFile> {
    let files = source.keys().filter_map(|variable| {
        let name = variable.strip_suffix("_FILE")?;
        let can_have_file = ["PAPERLESS_", "DEPAPER_"]
            .iter()
            .any(|start| name.starts_with(start));
        let is_setting = names::find(variable).is_some();
        let name = names::find(name).filter(|_| can_have_file && !is_setting)?;
        let name = name.name;
        Some(SecretFile {
            variable: variable.clone(),
            name,
        })
    });
    files.collect()
}

impl SecretFile {
    fn fill(&self, source: &mut Source, content: Vec<u8>, warnings: &mut Vec<String>) {
        let Self { variable, name } = self;
        source.remove(variable);
        let value = without_last_newline(content);
        if source
            .get(*name)
            .is_some_and(|direct| direct.value != value)
        {
            warnings.push(format!(
                "{name} and {variable} are both set, the content of the file counts"
            ));
        }
        let text = Text {
            value,
            secret: true,
        };
        source.insert((*name).into(), text);
    }
}

/// Editors and `echo` end a file with a newline that is not a part of the
/// password.
fn without_last_newline(mut content: Vec<u8>) -> OsString {
    if content.last() == Some(&b'\n') {
        content.pop();
        if content.last() == Some(&b'\r') {
            content.pop();
        }
    }
    OsString::from_vec(content)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_first_configuration_file_counts() {
        let directory = tempfile::tempdir().unwrap();
        let files = ["a", "b", "c"].map(|name| directory.path().join(name));
        std::fs::write(&files[1], "PAPERLESS_APP_TITLE=b").unwrap();
        std::fs::write(&files[2], "PAPERLESS_APP_TITLE=c\nPAPERLESS_APP_LOGO=c").unwrap();
        let mut values = Values::new([]);
        values.read_files(&files, false);
        assert_eq!(values.get("PAPERLESS_APP_TITLE"), Some("b".to_owned()));
        assert!(!values.is_set("PAPERLESS_APP_LOGO"));
    }
}
