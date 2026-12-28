//! Old names in bulk_edit. Only the envelope differs for the methods with
//! their own endpoint. Split and delete_pages also have their own page syntax.

use depaper_core::{FilePassword, Merge, PageEdit, PageOutput, SourceMode};
use serde_json::Value;

use super::{
    PageOperation, merge_options, operations, output, quarter_turns, results, source_mode,
};
use crate::api::{Failure, FieldKind, Fields};
use crate::texts::Text;

const GENERAL: &str = "non_field_errors";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in super::super) enum Method {
    Rotate,
    Merge,
    Edit,
    Unlock,
    Split,
    DeletePages,
}

impl Method {
    pub(in super::super) fn replacement(self) -> &'static str {
        match self {
            Self::Rotate => "rotate",
            Self::Merge => "merge",
            Self::Edit | Self::Split | Self::DeletePages => "edit_pdf",
            Self::Unlock => "remove_password",
        }
    }
}

#[derive(Default)]
pub(in super::super) struct Parameters {
    degrees: Option<i32>,
    password: Option<String>,
    operations: Option<Vec<PageOperation>>,
    pages: Option<Value>,
    merge: Merge,
    output: Option<PageOutput>,
    pub(in super::super) mode: SourceMode,
}

impl Parameters {
    /// With no method, describe all the fields for the API description.
    pub(in super::super) fn read(fields: &mut Fields<'_>, method: Option<Method>) -> Self {
        use Method::{DeletePages, Edit, Merge, Rotate, Split, Unlock};
        let mut given = Self::default();
        if matches!(method, None | Some(Rotate)) {
            given.degrees = fields
                .field("degrees")
                .about("For `rotate`. A multiple of 90.")
                .number(quarter_turns);
        }
        if matches!(method, None | Some(Edit | Unlock)) {
            given.output = Some(output(fields));
        }
        if matches!(method, None | Some(Edit)) {
            given.operations = operations(fields, false);
        }
        if matches!(method, None | Some(Unlock)) {
            given.password = fields
                .field("password")
                .about("For `remove_password`. Depaper does not store it.")
                .secret();
        }
        if matches!(method, None | Some(Split | DeletePages)) {
            let about = "For `split`, comma-separated page numbers or ranges like `1,2-4`. \
                         For `delete_pages`, a list of page numbers. Both count from 1.";
            given.pages = fields.field("pages").about(about).argument(FieldKind::Any);
        }
        match method {
            None | Some(Merge) => given.merge = merge_options(fields),
            Some(Split) => {
                given.merge.deletes_originals =
                    fields.field("delete_originals").boolean() == Some(true)
            }
            _ => {}
        }
        if !matches!(method, Some(Split | DeletePages)) {
            given.mode = source_mode(fields);
        }
        given
    }

    pub(in super::super) fn edit(self, method: Method) -> Result<PageEdit, Failure> {
        let wrong = |text| Failure::invalid(GENERAL, text);
        let output = || self.output.ok_or_else(|| wrong(Text::FieldRequired));
        Ok(match method {
            Method::Merge => PageEdit::Merge(self.merge),
            Method::Rotate => PageEdit::Turn {
                degrees: self.degrees.ok_or_else(|| wrong(Text::NoQuarterTurn))?,
            },
            Method::Edit => PageEdit::Choose {
                results: results(&self.operations.ok_or_else(|| wrong(Text::PagesMissing))?)?,
                output: output()?,
            },
            Method::Unlock => {
                let password = self.password.filter(|value| !value.trim().is_empty());
                PageEdit::RemovePassword {
                    password: FilePassword(password.ok_or_else(|| wrong(Text::FieldEmpty))?),
                    output: output()?,
                }
            }
            Method::Split => {
                let text = self.pages.as_ref().and_then(Value::as_str);
                let parts = text
                    .and_then(ranges)
                    .ok_or_else(|| wrong(Text::InvalidPageRanges))?;
                PageEdit::Split {
                    parts,
                    deletes_originals: self.merge.deletes_originals,
                }
            }
            Method::DeletePages => {
                let numbers = self.pages.as_ref().and_then(Value::as_array);
                let pages = numbers
                    .ok_or_else(|| wrong(Text::NoList))?
                    .iter()
                    .map(|value| {
                        let page = value.as_u64().and_then(|n| u32::try_from(n).ok());
                        page.filter(|&n| n > 0)
                            .ok_or_else(|| wrong(Text::InvalidPageNumbers))
                    })
                    .collect::<Result<_, _>>()?;
                PageEdit::DeletePages { pages }
            }
        })
    }
}

fn ranges(text: &str) -> Option<Vec<(u32, u32)>> {
    fn number(word: &str) -> Option<u32> {
        let digits = word.trim();
        if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        digits.parse().ok().filter(|&n| n > 0)
    }
    text.split(',')
        .map(|part| {
            let (first, last) = part.split_once('-').unwrap_or((part, part));
            let (first, last) = (number(first)?, number(last)?);
            (first <= last).then_some((first, last))
        })
        .collect()
}
