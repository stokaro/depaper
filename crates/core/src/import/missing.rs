//! What a document does not have from its file, in the words of the catalog.

use depaper_processing::{Missing, Names};
use depaper_texts::Text;
use serde_json::{Value, json};

/// The texts for the list in the record of an import. A later version can have
/// written a kind that this one does not know, and that one is left out.
pub fn texts(list: &Value) -> Vec<Text> {
    let list = list.as_array().into_iter().flatten();
    let known = list.filter_map(|part| match part["kind"] == WORKFLOWS {
        true => Some(Text::MissingWorkflows {
            count: part["count"].as_u64()?,
        }),
        false => serde_json::from_value(part.clone()).ok().map(text),
    });
    known.collect()
}

const WORKFLOWS: &str = "workflows";

/// The part of the list about workflows that perhaps should have run. It has no names: the
/// reader of a task may not see workflows.
pub(super) fn workflows(count: usize) -> Value {
    json!({"kind": WORKFLOWS, "count": count})
}

fn text(missing: Missing) -> Text {
    let named = |Names { count, names }: Names, text: fn(u64, String) -> Text| {
        let is_short = names.len() as u64 != count;
        let mut list = names.join(", ");
        if is_short {
            list.push_str(if list.is_empty() { "..." } else { ", ..." });
        }
        text(count, list)
    };
    match missing {
        Missing::Letters(names) => {
            named(names, |count, names| Text::MissingLetters { count, names })
        }
        Missing::Pictures(names) => {
            named(names, |count, names| Text::MissingPictures { count, names })
        }
        Missing::PartsOfPictures(names) => {
            named(names, |count, names| Text::DamagedPages { count, names })
        }
        Missing::LastPictures => Text::MissingLastPages,
        Missing::Slides { count } => Text::MissingSlides { count },
        Missing::DeletedText => Text::MissingDeletedText,
        Missing::CommentsOnlyInText => Text::OnlyTextComments,
        Missing::NotesOnlyInText => Text::OnlyTextNotes,
        Missing::HiddenSlidesOnlyInText => Text::OnlyTextHiddenSlides,
        Missing::HiddenSheetsOnlyInText => Text::OnlyTextHiddenSheets,
        Missing::Comments => Text::MissingComments,
        Missing::DeepTextBoxes => Text::MissingTextBoxes,
        Missing::DeepTables => Text::OnlyTextTables,
        Missing::CoveredParts => Text::CoveredParts,
        Missing::InsertedFiles { count } => Text::MissingInsertedFiles { count },
        Missing::Formulas { count } => Text::MissingResults { count },
        Missing::OldResults { count } => Text::OldResults { count },
        Missing::EmptyResults { count } => Text::EmptyResults { count },
        Missing::OtherSheets { count } => Text::MissingSheets { count },
        Missing::Cells { count } => Text::MissingCells { count },
        Missing::ChartCellLimit => Text::ChartCellLimit,
        Missing::Controls => Text::MissingControls,
        Missing::HeaderPictures => Text::MissingHeaderPictures,
        Missing::Charts { count } => Text::MissingCharts { count },
        Missing::Shapes { count } => Text::MissingShapes { count },
        Missing::ListNumbers { count } => Text::MissingListNumbers { count },
        Missing::Rules => Text::MissingRules,
        Missing::Macros => Text::MissingMacros,
        Missing::LastPagesOnlyInText { most } => Text::OnlyTextLastPages { most },
        Missing::Words(names) => named(names, |count, names| Text::MissingWords { count, names }),
        Missing::WordsOnlyInText(names) => {
            named(names, |count, names| Text::OnlyTextWords { count, names })
        }
        Missing::WordsOnlyOnPages(names) => {
            named(names, |count, names| Text::OnlyPagesWords { count, names })
        }
        Missing::Objects { count } => Text::MissingObjects { count },
        Missing::Equations { count } => Text::SimpleFormulas { count },
        Missing::Fields { count } => Text::EmptyFields { count },
        Missing::PicturesOnServers { count } => Text::PicturesOnServers { count },
        Missing::ClosedParts { count } => Text::MissingMailParts { count },
        Missing::Charsets(names) => {
            named(names, |count, names| Text::UnknownCharsets { count, names })
        }
        Missing::DamagedParts { count } => Text::MissingParts { count },
        Missing::EndOfPdf => Text::EndsTooEarly,
        Missing::PartsOfPdf => Text::DamagedPdf,
        Missing::PagesOfPdf { said, found } => Text::UnreadablePages { said, found },
        Missing::NotCompared => Text::MissingNotKnown,
        Missing::Other => Text::MissingOther,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_shorter_list_says_so() {
        let words =
            |count, names: &[&str]| json!([{"kind": "words", "count": count, "names": names}]);
        let expected = |count, names: &str| {
            let names = names.to_owned();
            vec![Text::MissingWords { count, names }]
        };
        assert_eq!(texts(&words(2, &["a", "b"])), expected(2, "a, b"));
        assert_eq!(texts(&words(70, &["a", "b"])), expected(70, "a, b, ..."));
        assert_eq!(texts(&words(70, &[])), expected(70, "..."));
    }

    #[test]
    fn a_damaged_scan_names_its_pages() {
        let list = json!([
            {"kind": "parts_of_pictures", "count": 2, "names": ["1", "4"]},
            {"kind": "last_pictures"},
        ]);
        let names = "1, 4".into();
        let expected = [
            Text::DamagedPages { count: 2, names },
            Text::MissingLastPages,
        ];
        assert_eq!(texts(&list), expected);
    }

    #[test]
    fn a_damaged_pdf_says_what_is_lost() {
        let list = json!([
            {"kind": "end_of_pdf"},
            {"kind": "parts_of_pdf"},
            {"kind": "pages_of_pdf", "said": 4, "found": 2},
        ]);
        let expected = [
            Text::EndsTooEarly,
            Text::DamagedPdf,
            Text::UnreadablePages { said: 4, found: 2 },
        ];
        assert_eq!(texts(&list), expected);
    }

    #[test]
    fn an_unknown_kind_hides_no_other() {
        let list = json!([{"kind": "smells"}, 7, {"kind": "deleted_text"}]);
        assert_eq!(texts(&list), [Text::MissingDeletedText]);
        assert_eq!(texts(&Value::Null), []);
    }
}
