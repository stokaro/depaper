//! Whether a trigger is for a document. All filters of a trigger must fit, and a trigger
//! without filters is for every document.

use depaper_matching::{Rule, Rules};

use super::Subject;
use crate::matching;
use crate::pattern::Pattern;
use crate::workflow::WorkflowTrigger;

/// The way of a file into the archive, with the numbers of the API.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    Folder = 1,
    Api = 2,
    Mail = 3,
    Interface = 4,
}

/// A file before its import.
#[derive(Clone, Debug)]
pub(crate) struct Arrival {
    pub source: Source,
    /// The name that the file had when it came.
    pub name: String,
    /// The place in the consumption folder. For every other source, it is only the name:
    /// the place of an upload on the server has no meaning for a user.
    pub path: String,
    pub mail_rule: Option<i64>,
}

impl WorkflowTrigger {
    /// Whether the trigger is for this file. Its other filters have no meaning before there
    /// is a document.
    pub(super) fn is_for_file(&self, file: &Arrival) -> bool {
        let sources = self.sources();
        let rule = self.references.one("filter_mailrule");
        (sources.is_empty() || sources.contains(&(file.source as i32)))
            && rule.is_none_or(|rule| file.mail_rule == Some(rule))
            && self.has_name(&file.name)
            && self.filter_path.as_deref().is_none_or(|path| {
                // Upper and lower case are different names in a folder.
                Pattern::new(path, false).fits(&file.path)
            })
    }

    fn has_name(&self, name: &str) -> bool {
        let pattern = self.filter_filename.as_deref();
        pattern.is_none_or(|pattern| Pattern::without_case(pattern).fits(name))
    }

    /// The rule for the text of the document, if the trigger has one. Its answer goes to
    /// [`Self::is_for`].
    pub(super) fn rule(&self) -> Option<Rule> {
        matching::rule(
            self.match_algorithm,
            &self.match_text,
            self.match_ignores_case,
        )
    }

    /// Whether the trigger is for this document, apart from its query for custom fields.
    /// `name` is the original name of the file.
    pub(super) fn is_for(&self, subject: &Subject, name: &str, fits_text: bool) -> bool {
        let all = |field: &str| self.references.all(field);
        let has = |tag: &i64| subject.tags.contains(tag);
        let one_of = all("filter_has_tags");
        let is_right = |value: Option<i64>, [one, any, not]: [&str; 3]| {
            let any = all(any);
            self.references
                .one(one)
                .is_none_or(|wanted| value == Some(wanted))
                && (any.is_empty() || value.is_some_and(|value| any.contains(&value)))
                && value.is_none_or(|value| !all(not).contains(&value))
        };
        fits_text
            && self.has_name(name)
            && (one_of.is_empty() || one_of.iter().any(has))
            && all("filter_has_all_tags").iter().all(has)
            && !all("filter_has_not_tags").iter().any(has)
            && is_right(
                subject.correspondent,
                [
                    "filter_has_correspondent",
                    "filter_has_any_correspondents",
                    "filter_has_not_correspondents",
                ],
            )
            && is_right(
                subject.document_type,
                [
                    "filter_has_document_type",
                    "filter_has_any_document_types",
                    "filter_has_not_document_types",
                ],
            )
            && is_right(
                subject.storage_path,
                [
                    "filter_has_storage_path",
                    "filter_has_any_storage_paths",
                    "filter_has_not_storage_paths",
                ],
            )
    }
}

/// The rules of some triggers for one search. A text stays the same while workflows run, so
/// one search is enough for all of them.
pub(super) fn rules<'a>(triggers: impl Iterator<Item = &'a WorkflowTrigger>) -> (Vec<i64>, Rules) {
    let with_rule = triggers.filter_map(|trigger| Some((trigger.id, trigger.rule()?)));
    let (triggers, rules): (Vec<_>, Vec<_>) = with_rule.unzip();
    (triggers, Rules::new(rules))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::label::MatchAlgorithm;
    use crate::workflow::References;

    fn trigger(change: impl FnOnce(&mut WorkflowTrigger)) -> WorkflowTrigger {
        let mut trigger = WorkflowTrigger::usual();
        change(&mut trigger);
        trigger
    }

    fn with(references: &[(&'static str, &[i64])]) -> WorkflowTrigger {
        let references = references.iter().map(|(name, ids)| (*name, ids.to_vec()));
        let references = References::default().with(references.collect());
        trigger(|trigger| trigger.references = references)
    }

    /// As observed on a running v3.6.3.
    #[test]
    fn a_file_has_its_source_and_its_names() {
        let file = |source, name: &str, path: &str| Arrival {
            source,
            name: name.into(),
            path: path.into(),
            mail_rule: None,
        };
        let upload = file(Source::Api, "inv 1.txt", "inv 1.txt");
        let scan = file(Source::Folder, "inv 1.txt", "/consume/In/inv 1.txt");
        for (sources, of_upload, of_scan) in [
            (&[][..], true, true),
            (&[1], false, true),
            (&[2, 3], true, false),
        ] {
            let texts: Vec<_> = sources.iter().map(ToString::to_string).collect();
            let trigger = trigger(|trigger| trigger.sources = texts.join(","));
            assert_eq!(trigger.is_for_file(&upload), of_upload, "{sources:?}");
            assert_eq!(trigger.is_for_file(&scan), of_scan, "{sources:?}");
        }
        for (name, path, of_upload, of_scan) in [
            (Some("INV*"), None, true, true),
            (Some("inv"), None, false, false),
            (None, Some("*/In/*"), false, true),
            (None, Some("*/in/*"), false, false),
            (None, Some("inv*"), true, false),
        ] {
            let trigger = trigger(|trigger| {
                trigger.sources = String::new();
                trigger.filter_filename = name.map(Into::into);
                trigger.filter_path = path.map(Into::into);
            });
            assert_eq!(trigger.is_for_file(&upload), of_upload, "{name:?} {path:?}");
            assert_eq!(trigger.is_for_file(&scan), of_scan, "{name:?} {path:?}");
        }
        // The other filters are for documents.
        let trigger = trigger(|trigger| {
            trigger.references = References::default().with(vec![("filter_has_tags", vec![9])]);
            trigger.match_algorithm = MatchAlgorithm::AnyWord as i32;
        });
        assert!(trigger.is_for_file(&upload));
        let of_rule = with(&[("filter_mailrule", &[3])]);
        assert!(!of_rule.is_for_file(&upload));
        let mail = Arrival {
            source: Source::Mail,
            mail_rule: Some(3),
            ..upload
        };
        assert!(of_rule.is_for_file(&mail));
    }

    #[test]
    fn a_document_has_to_fit_every_filter() {
        let bare = Subject::default();
        let full = Subject {
            tags: vec![1, 2],
            correspondent: Some(5),
            document_type: Some(6),
            storage_path: Some(7),
            ..Subject::default()
        };
        for (references, of_bare, of_full) in [
            (&[][..], true, true),
            (&[("filter_has_tags", &[2, 9][..])], false, true),
            (&[("filter_has_tags", &[9])], false, false),
            (&[("filter_has_all_tags", &[1, 2])], false, true),
            (&[("filter_has_all_tags", &[1, 9])], false, false),
            (&[("filter_has_not_tags", &[2, 9])], true, false),
            (&[("filter_has_correspondent", &[5])], false, true),
            (&[("filter_has_correspondent", &[4])], false, false),
            (&[("filter_has_any_correspondents", &[4, 5])], false, true),
            // Without a value, a document passes this one.
            (&[("filter_has_not_correspondents", &[5])], true, false),
            (&[("filter_has_not_correspondents", &[4])], true, true),
            (&[("filter_has_not_document_types", &[6])], true, false),
            (&[("filter_has_any_storage_paths", &[7])], false, true),
            (
                &[
                    ("filter_has_tags", &[1]),
                    ("filter_has_not_storage_paths", &[7]),
                ],
                false,
                false,
            ),
        ] {
            let trigger = with(references);
            assert_eq!(
                trigger.is_for(&bare, "a.txt", true),
                of_bare,
                "{references:?}"
            );
            assert_eq!(
                trigger.is_for(&full, "a.txt", true),
                of_full,
                "{references:?}"
            );
            assert!(!trigger.is_for(&full, "a.txt", false));
        }
        let named = trigger(|trigger| {
            trigger.filter_filename = Some("[hi]nv*".into());
            // These two are only for a file before its import.
            trigger.filter_path = Some("/nowhere/*".into());
            trigger.sources = "1".into();
        });
        assert!(named.is_for(&bare, "INV 7.pdf", true));
        assert!(!named.is_for(&bare, "my inv.pdf", true));
    }
}
