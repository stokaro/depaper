//! Validation is independent of the language data installed on this server.
use std::collections::{BTreeMap, BTreeSet};

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, LockType, Order, Query};
use depaper_processing::Languages;
use depaper_texts::Text;
use jiff::{civil::date, fmt::strtime};

use super::{OcrTemplate, OcrZone};
use crate::{Actor, Error, Kind, Problems, access};

pub(super) fn zones(template: &OcrTemplate, problems: &mut Problems) {
    let mut names = BTreeSet::new();
    let mut outside = false;
    for (index, z) in template.zones.iter().enumerate() {
        let mut wrong = |key, text| problems.add_in_list("zones", index, key, text);
        let width = z.source_width.unwrap_or(template.source_width);
        let height = z.source_height.unwrap_or(template.source_height);
        let fits = |start: i32, length: i32, size: i32| {
            start >= 0 && length > 0 && start.checked_add(length).is_some_and(|end| end <= size)
        };
        if !fits(z.x, z.width, width) || !fits(z.y, z.height, height) {
            outside = true;
        }
        if !template.replace_zones {
            continue;
        }
        zone(z, &mut wrong);
        names.insert(&z.name);
    }
    if outside && problems.is_empty() {
        problems.add("zones", Text::OcrOutsidePage);
    } else if template.replace_zones && names.len() != template.zones.len() && problems.is_empty() {
        problems.add("zones", Text::OcrDuplicateZone);
    }
}

pub(super) fn zone(z: &OcrZone, mut wrong: impl FnMut(&'static str, Text)) {
    if z.page.is_some_and(|page| page < -1 || page == 0) {
        wrong("page", Text::OcrZonePage);
    }
    if z.target != "custom_field" && z.custom_field_id.is_some() {
        wrong("custom_field", Text::OcrField);
    }
    if z.ocr_language.trim().is_empty() || Languages::parse(&z.ocr_language).is_err() {
        wrong(
            "ocr_language",
            Text::WrongRecognitionLanguage {
                language: z.ocr_language.clone(),
            },
        );
    }
    if !z.date_format.is_empty() && !reads_a_date(&z.date_format) {
        wrong("date_format", Text::OcrDateFormat);
    }
    if !z.validation_regex.is_empty()
        && let Err(error) = depaper_matching::check(&z.validation_regex)
    {
        wrong(
            "validation_regex",
            Text::WrongExpression {
                reason: error.to_string(),
            },
        );
    }
}

/// A format has to recover the date, including its year. Escaped percent
/// signs and literal text alone cannot supply parts of the date.
fn reads_a_date(format: &str) -> bool {
    // The API needs an explicit calendar year. Jiff also accepts shorthand
    // dates and ISO week years, which are outside the template contract.
    let mut codes = format.chars();
    let mut year = false;
    while let Some(c) = codes.next() {
        if c == '%' {
            match codes.next() {
                Some('Y' | 'y') => year = true,
                Some('D' | 'F' | 'x' | 'G' | 'Z' | 'z') | None => return false,
                _ => {}
            }
        }
    }
    let day = date(2024, 11, 23);
    let Ok(value) = strtime::format(format, day.at(13, 14, 15, 123_456_000)) else {
        return false;
    };
    year && jiff::civil::Date::strptime(format, value).is_ok_and(|parsed| parsed == day)
}

pub(super) fn stored_size(connection: &Connection, formats: &str) -> Result<(), Problems> {
    // MariaDB stores this JSON in a TEXT column. Count bytes after escaping
    // and including the keys, separators and quotes.
    if connection.system() == depaper_database::System::MariaDb
        && formats.len() > usize::from(u16::MAX)
    {
        return Err(Problems::one("combine_formats", Text::OcrFormatsTooLong));
    }
    Ok(())
}

pub(super) fn formats(template: &OcrTemplate, problems: &mut Problems) {
    let keys: BTreeSet<_> = template
        .zones
        .iter()
        .filter_map(|z| match z.target.as_str() {
            "custom_field" => z.custom_field_id.map(|id| id.to_string()),
            _ => Some(z.target.clone()),
        })
        .collect();
    for (key, value) in template.formats() {
        if !keys.contains(&key) {
            problems.add("combine_formats", Text::OcrFormatKey);
        }
        if !value.is_string() {
            problems.add("combine_formats", Text::NoText);
        }
    }
}

fn ids(zones: &[OcrZone]) -> BTreeSet<i64> {
    zones.iter().filter_map(|z| z.custom_field_id).collect()
}

pub(super) async fn fields(
    connection: &mut Connection,
    zones: &[OcrZone],
) -> Result<BTreeMap<i64, String>, Error> {
    let ids: Vec<_> = ids(zones).into_iter().collect();
    if ids.is_empty() {
        return Ok(BTreeMap::new());
    }
    let id = || Alias::new("id");
    let read = Query::select()
        .columns([id(), Alias::new("data_type")])
        .from(Alias::new(Kind::CustomField.place().table))
        .and_where(connection.system().id_in_set(Expr::col(id()), &ids))
        .order_by(id(), Order::Asc)
        .lock(LockType::Share)
        .take();
    let rows: Vec<(i64, String)> = connection.fetch_all(&read).await?;
    Ok(rows.into_iter().collect())
}

pub(super) async fn references(
    connection: &mut Connection,
    actor: &Actor,
    old: Option<&OcrTemplate>,
    zones: &[OcrZone],
    problems: &mut Problems,
) -> Result<(), Error> {
    let previous = old.map(|t| ids(&t.zones)).unwrap_or_default();
    let added = ids(zones).difference(&previous).copied().collect();
    let kind = Kind::CustomField;
    let missing = actor.unknown(connection, kind, added).await?;
    let types = fields(connection, zones).await?;
    for (index, zone) in zones.iter().enumerate() {
        let Some(id) = zone.custom_field_id else {
            continue;
        };
        let problem = match types.get(&id).map(String::as_str) {
            None => access::unknown(kind, id),
            Some(_) if missing.contains(&id) => access::unknown(kind, id),
            Some("select" | "documentlink") => Text::OcrField,
            Some(_) => continue,
        };
        problems.add_in_list("zones", index, "custom_field", problem);
    }
    Ok(())
}
