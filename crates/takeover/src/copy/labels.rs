//! Tags and everything else that a user gives to documents, saved views and
//! templates.

use std::collections::{HashMap, HashSet};

use depaper_database::{folded, sort_key};

use super::{Copy, Known, row};
use crate::Error;
use crate::old::{
    Correspondent, CustomField, DocumentType, FilterRule, OcrTemplate, OcrZone, SavedView,
    StoragePath, Tag,
};
use crate::portion::Portion;

/// How many characters a name can have in each table here.
const LENGTH: usize = 128;

const TEMPLATE_NUMBERS: &str =
    "numbers of OCR templates that do not fit, which are the nearest possible ones now";

impl Copy<'_, '_> {
    pub async fn labels(&mut self) -> Result<(), Error> {
        let mut tags = self.all::<Tag>("ORDER BY id").await?;
        let ids: HashSet<i64> = tags.iter().map(|tag| tag.id).collect();
        let mut names = self.names("tag", "documents_tag", LENGTH).await?;
        // A tag must come after its parent.
        let mut portion = Portion::default();
        while !tags.is_empty() {
            let count = tags.len();
            let (ready, waiting): (Vec<_>, Vec<_>) = tags.into_iter().partition(|tag| {
                tag.parent_id
                    .is_none_or(|parent| !ids.contains(&parent) || self.known.has("tag", parent))
            });
            tags = waiting;
            // Tags that are above each other in a circle become top tags.
            let circle = ready.is_empty();
            let ready = match circle {
                true => std::mem::take(&mut tags),
                false => ready,
            };
            for tag in &ready {
                if circle {
                    self.known.change(
                        "tags that were above each other in a circle, which are top tags now",
                    );
                }
                let (algorithm, pattern) = (tag.matching_algorithm, &tag.matching);
                self.known
                    .look_at_rule("tag", &tag.name, algorithm, pattern);
                let parent = tag.parent_id.filter(|_| !circle);
                let parent = self.known.reference("tag", parent);
                let owner = self.known.reference("user", tag.owner_id);
                let owners = [tag.owner_id, owner];
                let name = names.give(&mut self.known, tag.id, owners, tag.name.clone());
                portion.add(
                    "depaper_tags",
                    row! {
                        id: tag.id,
                        name_sort: sort_key(&name),
                        name_fold: folded(&name),
                        name: name,
                        color: tag.color.as_str(),
                        is_inbox_tag: tag.is_inbox_tag,
                        parent_id: parent,
                        match_text: tag.matching.as_str(),
                        match_algorithm: tag.matching_algorithm,
                        match_ignores_case: tag.is_insensitive,
                        owner_id: owner,
                    },
                );
            }
            for tag in ready {
                self.known.add("tag", tag.id);
                let names = self.known.tag_names.entry(tag.name);
                names.and_modify(|id| *id = None).or_insert(Some(tag.id));
            }
            debug_assert!(tags.len() < count);
        }
        self.writer.write(portion).await?;

        let mut names = self
            .names("correspondent", "documents_correspondent", LENGTH)
            .await?;
        self.each("ORDER BY id", |known, portion, old: Correspondent| {
            known.add("correspondent", old.id);
            known.look_at_rule(
                "correspondent",
                &old.name,
                old.matching_algorithm,
                &old.matching,
            );
            let owner = known.reference("user", old.owner_id);
            let name = names.give(known, old.id, [old.owner_id, owner], old.name);
            portion.add(
                "depaper_correspondents",
                row! {
                    id: old.id,
                    name_sort: sort_key(&name),
                    name_fold: folded(&name),
                    name: name,
                    match_text: old.matching,
                    match_algorithm: old.matching_algorithm,
                    match_ignores_case: old.is_insensitive,
                    owner_id: owner,
                },
            );
            Ok(())
        })
        .await?;
        let mut names = self
            .names("document type", "documents_documenttype", LENGTH)
            .await?;
        self.each("ORDER BY id", |known, portion, old: DocumentType| {
            known.add("document_type", old.id);
            known.look_at_rule(
                "document type",
                &old.name,
                old.matching_algorithm,
                &old.matching,
            );
            let owner = known.reference("user", old.owner_id);
            let name = names.give(known, old.id, [old.owner_id, owner], old.name);
            portion.add(
                "depaper_document_types",
                row! {
                    id: old.id,
                    name_sort: sort_key(&name),
                    name_fold: folded(&name),
                    name: name,
                    match_text: old.matching,
                    match_algorithm: old.matching_algorithm,
                    match_ignores_case: old.is_insensitive,
                    owner_id: owner,
                },
            );
            Ok(())
        })
        .await?;
        let mut names = self
            .names("storage path", "documents_storagepath", LENGTH)
            .await?;
        self.each("ORDER BY id", |known, portion, old: StoragePath| {
            known.add("storage_path", old.id);
            known.look_at_rule(
                "storage path",
                &old.name,
                old.matching_algorithm,
                &old.matching,
            );
            let owner = known.reference("user", old.owner_id);
            let name = names.give(known, old.id, [old.owner_id, owner], old.name);
            portion.add(
                "depaper_storage_paths",
                row! {
                    id: old.id,
                    name_sort: sort_key(&name),
                    name_fold: folded(&name),
                    name: name,
                    path: old.path,
                    match_text: old.matching,
                    match_algorithm: old.matching_algorithm,
                    match_ignores_case: old.is_insensitive,
                    owner_id: owner,
                },
            );
            Ok(())
        })
        .await?;
        self.each("ORDER BY id", |known, portion, field: CustomField| {
            known.add("custom_field", field.id);
            let description = (field.name.clone(), field.data_type.clone());
            known.fields.insert(field.id, description);
            portion.add(
                "depaper_custom_fields",
                row! {
                    id: field.id,
                    name_sort: sort_key(&field.name),
                    name_fold: folded(&field.name),
                    name: field.name,
                    data_type: field.data_type,
                    extra_data: field.extra_data,
                    created_at: field.created,
                },
            );
            Ok(())
        })
        .await
    }

    pub async fn saved_views(&mut self) -> Result<(), Error> {
        // The old database allows several views with one name.
        let mut names: HashMap<(String, Option<i64>), i64> = HashMap::new();
        self.each("ORDER BY id", |known, portion, view: SavedView| {
            known.add("saved_view", view.id);
            let owner = known.reference("user", view.owner_id);
            let copies = names.entry((view.name.clone(), owner)).or_default();
            if *copies > 0 {
                known.change("saved views with the name of another one, which stay apart");
            }
            let page_size = known.in_32_bits(
                view.page_size,
                "saved views with a very large page size, which have the largest possible one now",
            );
            portion.add(
                "depaper_saved_views",
                row! {
                    id: view.id,
                    name_sort: sort_key(&view.name),
                    name_fold: folded(&view.name),
                    name: view.name,
                    name_copy: *copies,
                    icon: view.icon,
                    sort_field: view.sort_field,
                    sort_reverse: view.sort_reverse,
                    page_size: page_size,
                    display_mode: view.display_mode,
                    display_fields: view.display_fields,
                    owner_id: owner,
                },
            );
            *copies += 1;
            Ok(())
        })
        .await?;
        let mut position = Position::default();
        self.each(
            "ORDER BY saved_view_id, id",
            |known, portion, rule: FilterRule| {
                if known.has("saved_view", rule.saved_view_id) {
                    portion.add(
                        "depaper_saved_view_rules",
                        row! {
                            saved_view_id: rule.saved_view_id,
                            position: position.next(rule.saved_view_id),
                            rule_type: rule.rule_type,
                            value: rule.value,
                        },
                    );
                } else {
                    known.leave_out("rules without a saved view");
                }
                Ok(())
            },
        )
        .await
    }

    pub async fn ocr_templates(&mut self) -> Result<(), Error> {
        let table = "documents_ocrtemplate";
        let mut names = self.names("OCR template", table, LENGTH).await?;
        self.each("ORDER BY id", |known, portion, old: OcrTemplate| {
            known.add("ocr_template", old.id);
            let owner = known.reference("user", old.owner_id);
            let name = names.give(known, old.id, [old.owner_id, owner], old.name);
            // A version stands for its document.
            let sample = old
                .sample_document_id
                .map(|id| known.document(id).unwrap_or((id, None)));
            if let Some((_, Some(_))) = sample {
                known.change(
                    "OCR templates with a version as their sample, which have its document now",
                );
            }
            portion.add(
                "depaper_ocr_templates",
                row! {
                    id: old.id,
                    name_sort: sort_key(&name),
                    name: name,
                    match_text: old.matching,
                    match_algorithm: old.matching_algorithm,
                    match_ignores_case: old.is_insensitive,
                    source_width: known.in_32_bits(old.source_width, TEMPLATE_NUMBERS),
                    source_height: known.in_32_bits(old.source_height, TEMPLATE_NUMBERS),
                    sample_document_id:
                        known.reference("document", sample.map(|(document, _)| document)),
                    is_enabled: old.enabled,
                    combine_formats: old.combine_formats,
                    created_at: old.created,
                    modified_at: old.updated,
                    owner_id: owner,
                },
            );
            Ok(())
        })
        .await?;
        self.each("ORDER BY id", |known, portion, zone: OcrZone| {
            if known.has("ocr_template", zone.template_id) {
                add_zone(known, portion, zone);
            } else {
                known.leave_out("zones without an OCR template");
            }
            Ok(())
        })
        .await
    }
}

fn add_zone(known: &mut Known, portion: &mut Portion, zone: OcrZone) {
    portion.add(
        "depaper_ocr_zones",
        row! {
            id: zone.id,
            template_id: zone.template_id,
            name: zone.name,
            target: zone.target,
            custom_field_id: known.reference("custom_field", zone.custom_field_id),
            page: known.in_32_bits(zone.page, TEMPLATE_NUMBERS),
            x: known.in_32_bits(zone.x, TEMPLATE_NUMBERS),
            y: known.in_32_bits(zone.y, TEMPLATE_NUMBERS),
            width: known.in_32_bits(zone.width, TEMPLATE_NUMBERS),
            height: known.in_32_bits(zone.height, TEMPLATE_NUMBERS),
            source_width: known.in_32_bits(zone.zone_source_width, TEMPLATE_NUMBERS),
            source_height: known.in_32_bits(zone.zone_source_height, TEMPLATE_NUMBERS),
            ocr_language: zone.ocr_language,
            transform: zone.transform,
            date_format: zone.date_format,
            validation_regex: zone.validation_regex,
            position: known.in_32_bits(zone.order, TEMPLATE_NUMBERS),
        },
    );
}

/// Numbers the rows of each group, when the rows of a group come together.
#[derive(Default)]
pub struct Position {
    group: Option<i64>,
    next: i64,
}

impl Position {
    pub fn next(&mut self, group: i64) -> i64 {
        if self.group != Some(group) {
            self.group = Some(group);
            self.next = 0;
        }
        self.next += 1;
        self.next - 1
    }
}
