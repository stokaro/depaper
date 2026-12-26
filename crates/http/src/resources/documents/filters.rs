//! The names of the filters and orders for a list of documents.

use depaper_core::{DatePart, Document, Filter, Order, Related, TextMatch, TimeOf};

use super::search;
use crate::api::{Filters, names, offsets, times, year};
use crate::texts::Text;

pub(super) const ORDERS: &[(&str, Order<Document>)] = &[
    ("id", Document::BY_ID),
    ("title", Document::BY_TITLE),
    ("correspondent__name", Document::BY_CORRESPONDENT),
    ("document_type__name", Document::BY_DOCUMENT_TYPE),
    ("storage_path__name", Document::BY_STORAGE_PATH),
    ("created", Document::BY_CREATED),
    ("added", Document::BY_ADDED),
    ("modified", Document::BY_MODIFIED),
    ("archive_serial_number", Document::BY_SERIAL_NUMBER),
    ("num_notes", Document::BY_NOTE_COUNT),
    ("owner", Document::BY_OWNER),
    ("page_count", Document::BY_PAGE_COUNT),
];

/// Reads the filters of the document list. Every other place that selects
/// documents uses this function too, so the same filter has the same result
/// everywhere.
pub(super) fn read(filters: &mut Filters<'_, Document>) {
    filters.ids();
    texts(filters);
    references(filters);
    tags_and_fields(filters);
    numbers_and_dates(filters);
    files_and_sharing(filters);
    search::describe(filters);
    // This one is #208.
    filters.missing(&["more_like_id"]);
}

/// The order by a custom field has the ID of the field in its name.
pub(super) fn field_order(name: &str) -> Result<Option<Order<Document>>, Text> {
    let Some(id) = name.strip_prefix("custom_field_") else {
        return Ok(None);
    };
    let is_id = !id.is_empty() && id.bytes().all(|digit| digit.is_ascii_digit());
    let id = is_id.then(|| id.parse().ok()).flatten();
    id.map(|id| Some(Document::by_field(id))).ok_or(Text::NoId)
}

macro_rules! text_names {
    ($name:literal) => {
        names!($name: "istartswith", "iendswith", "icontains", "iexact")
    };
}

macro_rules! limit_names {
    ($name:literal) => {
        names!($name: "gt", "gte", "lt", "lte")
    };
}

fn texts(filters: &mut Filters<'_, Document>) {
    type Make = fn(TextMatch) -> Filter<Document>;
    for (subject, names, make) in [
        (
            "The title",
            text_names!("title"),
            Document::with_title as Make,
        ),
        (
            "The name of the first file at its upload",
            text_names!("original_filename"),
            Document::with_original_name,
        ),
        (
            "The checksum (SHA-256) of the first file",
            text_names!("checksum"),
            Document::with_checksum,
        ),
        (
            "The text of the newest version",
            text_names!("content"),
            Document::with_content,
        ),
    ] {
        filters.part(subject, names, make);
    }
    for (subject, names, related) in [
        (
            "The name of the correspondent",
            text_names!("correspondent__name"),
            Related::Correspondent,
        ),
        (
            "The name of the document type",
            text_names!("document_type__name"),
            Related::DocumentType,
        ),
        (
            "The name of the storage path",
            text_names!("storage_path__name"),
            Related::StoragePath,
        ),
        ("The name of a tag", text_names!("tags__name"), Related::Tag),
    ] {
        filters.part(subject, names, |name| Document::with_name_of(related, name));
    }
    let text = "Each word is in the title, in the name of the correspondent or in the text. \
                Quotation marks keep words together.";
    filters.checked_text("search", text, |text| {
        let words = Document::MOST_WORDS;
        Document::with_words(&text).ok_or(Text::TooManyWords { words })
    });
    let text = "The title or the text contains this text. Deprecated.";
    filters.text("title_content", text, Document::with_title_or_content);
}

fn references(filters: &mut Filters<'_, Document>) {
    for (what, [is_null, id, any, none], related) in [
        (
            "correspondent",
            names!("correspondent": "isnull", "id", "id__in", "id__none"),
            Related::Correspondent,
        ),
        (
            "document type",
            names!("document_type": "isnull", "id", "id__in", "id__none"),
            Related::DocumentType,
        ),
        (
            "storage path",
            names!("storage_path": "isnull", "id", "id__in", "id__none"),
            Related::StoragePath,
        ),
        (
            "owner",
            names!("owner": "isnull", "id", "id__in", "id__none"),
            Related::Owner,
        ),
    ] {
        let text = format!("Only documents without a value for {what}, or only the others");
        filters.boolean(is_null, text, |is_null| Document::has(related, !is_null));
        filters.number(id, format!("The ID of the {what}"), |id| {
            Document::with_any(related, vec![id])
        });
        let text = format!("The {what} is one of these IDs with commas");
        filters.numbers(any, text, |ids| Document::with_any(related, ids));
        let text = format!("The {what} is none of these IDs with commas, or missing");
        filters.lenient_numbers(none, text, |ids| Document::with_none(related, ids));
    }
}

fn tags_and_fields(filters: &mut Filters<'_, Document>) {
    filters.number("tags__id", "The ID of a tag", |id| {
        Document::with_any(Related::Tag, vec![id])
    });
    for (what, [any, all, none], related) in [
        (
            "tags",
            names!("tags__id": "in", "all", "none"),
            Related::Tag,
        ),
        (
            "custom fields",
            names!("custom_fields__id": "in", "all", "none"),
            Related::CustomField,
        ),
    ] {
        let text = |count| format!("The document has {count} of these {what}, IDs with commas");
        filters.lenient_numbers(any, text("at least one"), |ids| {
            Document::with_any(related, ids)
        });
        filters.lenient_numbers(all, text("all"), |ids| Document::with_all(related, ids));
        filters.lenient_numbers(none, text("none"), |ids| Document::with_none(related, ids));
    }
    let text = "Whether the document has a tag";
    filters.boolean("is_tagged", text, |has| Document::has(Related::Tag, has));
    let text = "Whether the document has an inbox tag";
    filters.plain_boolean("is_in_inbox", text, Document::is_in_inbox);
    let text = "Whether the document has a custom field";
    filters.boolean("has_custom_fields", text, |has| {
        Document::has(Related::CustomField, has)
    });
    let text =
        "The name of a custom field, its value or its choice contains this text. Deprecated.";
    filters.text("custom_fields__icontains", text, Document::with_field_text);
    let text = "A query for the values of custom fields, as JSON: \
                `[field, operator, value]`, `[\"AND\", [query, ...]]`, `[\"OR\", [query, ...]]` or \
                `[\"NOT\", query]`. The documentation has the operators of each type.";
    filters.field_query(text, Document::with_field_values);
}

fn numbers_and_dates(filters: &mut Filters<'_, Document>) {
    let text = "The archive serial number";
    filters.number("archive_serial_number", text, |number| {
        Document::with_serial_number(number..=number)
    });
    let names = limit_names!("archive_serial_number");
    filters.number_limits(names, Document::with_serial_number);
    let text = "Only documents without a serial number, or only the others";
    filters.boolean("archive_serial_number__isnull", text, |is_null| {
        Document::has_serial_number(!is_null)
    });

    let [of_year, of_month, of_day] = names!("created": "year", "month", "day");
    filters.number(of_year, "The year of the date", |number| {
        Document::created(year(number))
    });
    filters.number(of_month, "The month of the date, from 1", |month| {
        Document::created_in(DatePart::Month, month)
    });
    filters.number(of_day, "The day of the month of the date", |day| {
        Document::created_in(DatePart::Day, day)
    });
    filters.day_limits(limit_names!("created"), Document::created);
    filters.day_limits(limit_names!("created__date"), Document::created);

    // The time zone of the server decides which day it was.
    let zone = filters.zone();
    for (what, time, [of_year, of_month, of_day], limits, day_limits) in [
        (
            "import",
            TimeOf::Import,
            names!("added": "year", "month", "day"),
            limit_names!("added"),
            limit_names!("added__date"),
        ),
        (
            "last change",
            TimeOf::LastChange,
            names!("modified": "year", "month", "day"),
            limit_names!("modified"),
            limit_names!("modified__date"),
        ),
    ] {
        filters.number(of_year, format!("The year of the {what}"), |number| {
            Document::at(time, times(year(number), zone))
        });
        filters.number(of_month, format!("The month of the {what}"), |month| {
            Document::at_part(time, DatePart::Month, month, offsets(zone))
        });
        let text = format!("The day of the month of the {what}");
        filters.number(of_day, text, |day| {
            Document::at_part(time, DatePart::Day, day, offsets(zone))
        });
        filters.time_limits(limits, |limits| Document::at(time, limits));
        filters.day_limits(day_limits, |days| Document::at(time, times(days, zone)));
    }
}

fn files_and_sharing(filters: &mut Filters<'_, Document>) {
    let text = "The type of the first file contains this text, for example `image/`";
    filters.text("mime_type", text, Document::with_mime_type);
    let text = "Whether another document has the same first file, also one in the trash";
    filters.boolean("has_duplicates", text, Document::has_duplicates);
    let text = "The ID of a user: the documents of this user that others can see through a grant";
    filters.number("shared_by__id", text, Document::shared_by);
}
