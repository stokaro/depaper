//! What the archive file does not have, although the original has it.
//!
//! Each loss goes into the report. The original keeps everything.

use std::collections::BTreeMap;

use lopdf::{Dictionary, Document, Object, ObjectId};

/// Losses that belong to no page.
pub fn of_document(document: &Document) -> Vec<String> {
    let mut losses = Vec::new();
    let Ok(catalog) = document.catalog() else {
        return losses;
    };
    let entry = |from: &Dictionary, key: &str| {
        let entry = from.get_deref(key.as_bytes(), document);
        entry.and_then(Object::as_dict).ok().cloned()
    };
    if entry(catalog, "Outlines").is_some_and(|outlines| outlines.has(b"First")) {
        losses.push("bookmarks".into());
    }
    if catalog.has(b"StructTreeRoot") {
        losses.push("the structure for screen readers".into());
    }
    let names = entry(catalog, "Names").unwrap_or_default();
    if names.has(b"EmbeddedFiles") || catalog.has(b"AF") {
        losses.push("attached files".into());
    }
    if names.has(b"JavaScript") || catalog.has(b"OpenAction") || catalog.has(b"AA") {
        losses.push("actions that run by themselves".into());
    }
    if catalog.has(b"OCProperties") {
        losses.push("layers: each page is as a viewer shows it at first".into());
    }
    if catalog.has(b"PageLabels") {
        losses.push("own page numbers".into());
    }
    let form = entry(catalog, "AcroForm").unwrap_or_default();
    if form.has(b"XFA") {
        losses.push("a form of the kind XFA".into());
    }
    // The first bit says that there is a signature.
    let flags = form.get(b"SigFlags").and_then(Object::as_i64);
    if flags.is_ok_and(|flags| flags & 1 != 0) {
        losses.push("signatures: the archive file has a new content".into());
    }
    losses
}

/// Links, notes and form fields of a page.
pub fn of_page(document: &Document, page: ObjectId) -> Vec<String> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut count = |what: String| *counts.entry(what).or_default() += 1;
    let annotations = document
        .get_dictionary(page)
        .and_then(|page| page.get_deref(b"Annots", document))
        .and_then(Object::as_array);
    for annotation in annotations.into_iter().flatten() {
        let annotation = document.dereference(annotation);
        let Ok(annotation) = annotation.and_then(|(_, object)| object.as_dict()) else {
            continue;
        };
        let kind = annotation.get(b"Subtype").and_then(Object::as_name);
        let kind = String::from_utf8_lossy(kind.unwrap_or_default()).into_owned();
        let is_drawn = annotation
            .get_deref(b"AP", document)
            .and_then(Object::as_dict)
            .is_ok_and(|appearances| appearances.has(b"N"));
        match kind.as_str() {
            "Popup" => continue,
            "Link" => count("link".into()),
            "Widget" => count("form field, only its value is part of the page".into()),
            "FileAttachment" => count("attached file".into()),
            _ if !is_drawn => count(format!(
                "{kind} without a picture of its own, as PDFium draws it"
            )),
            _ => count(format!("{kind}, only its picture is part of the page")),
        }
        let note = annotation.get_deref(b"Contents", document);
        let has_text = note
            .and_then(Object::as_str)
            .is_ok_and(|text| !text.is_empty());
        if has_text && !matches!(kind.as_str(), "Link" | "Widget") {
            count("text of a note".into());
        }
    }
    let losses = counts.into_iter();
    losses
        .map(|(what, count)| format!("{count} x {what}"))
        .collect()
}
