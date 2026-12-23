//! Where the values come from, and which source wins.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::ErrorKind;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};

use crate::file;
use crate::names::{self, State};
use crate::value::{Refusal, Value};

/// The values of one source, by name.
type Source = BTreeMap<String, Text>;

#[derive(Debug)]
struct Text {
    value: OsString,
    /// The content of a secret file never appears in a message, even when the
    /// setting itself is not a secret.
    secret: bool,
}

/// The values from all sources, and what a user has to know about them.
#[derive(Debug, Default)]
pub(crate) struct Values {
    values: Source,
    pub problems: Vec<String>,
    pub warnings: Vec<String>,
    pub notes: Vec<String>,
}

impl Values {
    /// Reads the environment and the first configuration file that exists.
    /// `files` are the usual places of that file.
    pub fn read(
        environment: impl IntoIterator<Item = (OsString, OsString)>,
        files: &[PathBuf],
    ) -> Self {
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
        read_secret_files(&mut values.values, &mut values.warnings);
        if let Some(path) = values.configuration_file(files) {
            values.read_file(&path);
        }
        values.check_names();
        values
    }

    fn configuration_file(&mut self, files: &[PathBuf]) -> Option<PathBuf> {
        let exists = |path: &Path| path.try_exists().unwrap_or(false);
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

    fn read_file(&mut self, path: &Path) {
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
                let problem = format!("the configuration file {shown} cannot be read: {error}");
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
        read_secret_files(&mut source, &mut self.warnings);
        for (name, text) in source {
            self.values.entry(name).or_insert(text);
        }
    }

    /// Checks the values that have no field in `Settings`, and tells the user
    /// about names without an effect.
    fn check_names(&mut self) {
        let (mut unknown, mut planned, mut not_needed) = (vec![], vec![], vec![]);
        for (name, text) in &self.values {
            let Some(setting) = names::find(name) else {
                if name.starts_with("PAPERLESS_") && !names::is_from_kubernetes(name) {
                    unknown.push(name.as_str());
                }
                continue;
            };
            match setting.state {
                State::Used => {}
                State::Planned(_) => planned.push(setting.name),
                State::NotNeeded => not_needed.push(setting.name),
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
        if !planned.is_empty() {
            self.warnings.push(format!(
                "this version of Depaper does not use these settings yet: {}",
                planned.join(", ")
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
        match T::parse(text.value.to_str()?) {
            Ok(value) => Some(value),
            Err(refusal) => {
                self.problems.push(problem(name, text, refusal));
                None
            }
        }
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

    pub fn is_set(&self, name: &str) -> bool {
        self.values.contains_key(name)
    }

    pub fn is_filled(&self, name: &str) -> bool {
        let text = self.values.get(name);
        text.is_some_and(|text| !text.value.is_empty())
    }
}

fn problem(name: &str, text: &Text, refusal: Refusal) -> String {
    match refusal {
        Refusal::Expected(what) if text.secret => format!("{name} must be {what}"),
        Refusal::Expected(what) => format!("{name} is {:?}, but it must be {what}", text.value),
        Refusal::Hidden(reason) => format!("{name} {reason}"),
    }
}

/// Puts the content of the file that `PAPERLESS_<NAME>_FILE` names into
/// `PAPERLESS_<NAME>`. Settings that end in `_FILE` themselves stay as they
/// are, because they are in the list of names.
fn read_secret_files(source: &mut Source, warnings: &mut Vec<String>) {
    let variables: Vec<_> = source.keys().cloned().collect();
    for variable in variables {
        let name = match variable.strip_suffix("_FILE") {
            Some(name) if name.starts_with("PAPERLESS_") => name,
            _ => continue,
        };
        if names::find(&variable).is_some() || names::find(name).is_none() {
            continue;
        }
        let path = source
            .remove(&variable)
            .expect("the name is from the source");
        // The path is not in the warning: it is the password itself when the
        // user has mistaken one variable for the other.
        match std::fs::read(path.value) {
            Ok(content) => {
                let value = without_last_newline(content);
                if source.get(name).is_some_and(|direct| direct.value != value) {
                    warnings.push(format!(
                        "{name} and {variable} are both set, the content of the file counts"
                    ));
                }
                source.insert(
                    name.into(),
                    Text {
                        value,
                        secret: true,
                    },
                );
            }
            Err(error) => warnings.push(format!(
                "{variable} has no effect, because the file cannot be read: {error}"
            )),
        }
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
        let mut values = Values::read([], &files);
        assert_eq!(values.get("PAPERLESS_APP_TITLE"), Some("b".to_owned()));
        assert!(!values.is_set("PAPERLESS_APP_LOGO"));
    }
}
