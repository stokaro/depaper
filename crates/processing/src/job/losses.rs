//! What the archive file does not have, although the original has it.
//!
//! Each loss goes into the report. The original keeps everything.

use std::collections::BTreeMap;

use super::known;
use super::source::all_resources;
use crate::pdf::{Dictionary, Object, PdfFile};

/// Losses that belong to no page.
pub fn of_document(file: &PdfFile) -> Vec<String> {
    let mut losses = Vec::new();
    let Some(catalog) = file.catalog() else {
        return losses;
    };
    let nothing = Dictionary::new();
    let names = file.dictionary(catalog, "Names").unwrap_or(&nothing);
    let form = file.dictionary(catalog, "AcroForm").unwrap_or(&nothing);
    if catalog.has("StructTreeRoot") {
        losses.push("the structure for screen readers".into());
    }
    if names.has("EmbeddedFiles") || catalog.has("AF") || catalog.has("Collection") {
        losses.push("attached files".into());
    }
    if names.has("JavaScript") || catalog.has("AA") || starts_action(file, catalog) {
        losses.push("actions that run by themselves".into());
    }
    if catalog.has("OCProperties") {
        losses.push("layers: each page is as a viewer shows it at first".into());
    }
    if catalog.has("PageLabels") {
        losses.push("own page numbers".into());
    }
    if catalog.has("Threads") {
        losses.push("the order of articles".into());
    }
    let intents = file.array(catalog, "OutputIntents").unwrap_or_default();
    let is_for_print = |intent: &Object| {
        let intent = file.resolve(intent).as_dictionary();
        let kind = intent.and_then(|intent| file.entry(intent, "S")?.as_name());
        !kind.is_some_and(|kind| kind.starts_with(b"GTS_PDFA"))
    };
    if intents.iter().any(is_for_print) {
        losses.push("the colors of the printing press for which it was made (PDF/X)".into());
    }
    if form.has("XFA") {
        losses.push("a form of the kind XFA".into());
    }
    // The first bit says that there is a signature.
    let flags = file.entry(form, "SigFlags").and_then(Object::as_integer);
    if flags.unwrap_or(0) & 1 != 0 {
        losses.push("signatures: the archive file has a new content".into());
    }
    const DONE: [&[&str]; 2] = [
        &[
            "Type",
            "Version",
            "Pages",
            "Lang",
            "Outlines",
            "Dests",
            "Names",
            "Metadata",
            "OutputIntents",
            "PageLayout",
            "PageMode",
            "ViewerPreferences",
            "OpenAction",
        ],
        &[
            "StructTreeRoot",
            "MarkInfo",
            "AF",
            "Collection",
            "AA",
            "OCProperties",
            "PageLabels",
            "Threads",
            "AcroForm",
            "Extensions",
            "PieceInfo",
            "SpiderInfo",
            "Perms",
            "NeedsRendering",
        ],
    ];
    for (key, _) in catalog.iter() {
        if !DONE.iter().any(|list| known::has(list, key)) {
            let key = crate::child::plain(&String::from_utf8_lossy(key));
            losses.push(format!("the entry {key} of the document"));
        }
    }
    losses
}

/// A document can open at a place, or it can start an action.
fn starts_action(file: &PdfFile, catalog: &Dictionary) -> bool {
    let action = file.dictionary(catalog, "OpenAction");
    let kind = action.and_then(|action| file.entry(action, "S"));
    kind.is_some_and(|kind| kind.as_name() != Some(b"GoTo"))
}

/// Notes and form fields of a page. Links have their own module.
pub fn of_page(file: &PdfFile, page: u32) -> Vec<String> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut count = |what: &str| *counts.entry(what.into()).or_default() += 1;
    let Some(entries) = file.object(page).as_dictionary() else {
        return Vec::new();
    };
    if entries.has("AA") {
        count("action that runs by itself");
    }
    if ["TrimBox", "BleedBox", "ArtBox"]
        .iter()
        .any(|key| entries.has(key))
    {
        count("mark where a printing press cuts the paper");
    }
    if ["Trans", "Dur", "PresSteps"]
        .iter()
        .any(|key| entries.has(key))
    {
        count("effect for a presentation");
    }
    let resources = all_resources(file, page).into_iter();
    let drawings = resources.filter_map(|resources| file.dictionary(resources, "XObject"));
    let drawings = drawings.flat_map(Dictionary::iter);
    let drawings = drawings.filter_map(|(_, drawing)| Some(file.stream(drawing)?.dictionary));
    for part in drawings.chain([entries]) {
        if part.has("AF") {
            count("attached file");
        }
        if ["VP", "Measure", "PtData"].iter().any(|key| part.has(key)) {
            count("scale of a map or a plan");
        }
    }
    for note in file.array(entries, "Annots").unwrap_or_default() {
        let Some(note) = file.resolve(note).as_dictionary() else {
            continue;
        };
        let kind = file.entry(note, "Subtype").and_then(Object::as_name);
        let kind = String::from_utf8_lossy(kind.unwrap_or_default());
        let kind = crate::child::plain(&kind);
        let is_drawn = file
            .dictionary(note, "AP")
            .is_some_and(|looks| looks.has("N"));
        match kind.as_str() {
            "Popup" | "Link" => continue,
            "Widget" => count("form field, only its value is part of the page"),
            "FileAttachment" => count("attached file"),
            _ if !is_drawn => {
                count(&format!(
                    "{kind} without a picture of its own, as PDFium draws it"
                ));
            }
            _ => count(&format!("{kind}, only its picture is part of the page")),
        }
        let text = file.entry(note, "Contents").and_then(Object::as_text);
        if kind != "Widget" && text.is_some_and(|text| !text.is_empty()) {
            count("text of a note");
        }
    }
    let losses = counts.into_iter();
    losses
        .map(|(what, count)| format!("{count} x {what}"))
        .collect()
}

/// How a viewer shows the document at first, as far as it is harmless.
pub fn view(file: &PdfFile) -> Dictionary {
    let mut view = Dictionary::new();
    let Some(catalog) = file.catalog() else {
        return view;
    };
    let name = |entries: &Dictionary, key: &str, known: &[&str]| {
        let name = file.entry(entries, key).and_then(Object::as_name)?;
        known::has(known, name).then(|| Object::Name(name.to_vec()))
    };
    let layouts = ["SinglePage", "OneColumn", "TwoColumnLeft", "TwoColumnRight"];
    if let Some(layout) = name(catalog, "PageLayout", &layouts) {
        view.set("PageLayout", layout);
    }
    let modes = ["UseNone", "UseOutlines", "UseThumbs", "FullScreen"];
    if let Some(mode) = name(catalog, "PageMode", &modes) {
        view.set("PageMode", mode);
    }
    if let Some(wishes) = file.dictionary(catalog, "ViewerPreferences") {
        let mut copy = Dictionary::new();
        for key in [
            "HideToolbar",
            "HideMenubar",
            "HideWindowUI",
            "FitWindow",
            "CenterWindow",
            "DisplayDocTitle",
        ] {
            if let Some(value) = file.entry(wishes, key).and_then(Object::as_bool) {
                copy.set(key, value);
            }
        }
        if let Some(direction) = name(wishes, "Direction", &["L2R", "R2L"]) {
            copy.set("Direction", direction);
        }
        if !copy.is_empty() {
            view.set("ViewerPreferences", copy);
        }
    }
    view
}
