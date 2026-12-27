//! Tags and everything else that a user gives to documents, saved views and templates.

use depaper_database::FromRow;

use super::Records;
use super::record::{Field, Record, fields, time};
use crate::Error;

/// What correspondents, document types, storage paths and tags have in common.
#[derive(FromRow)]
struct Label {
    id: i64,
    name: String,
    match_text: String,
    match_algorithm: i32,
    match_ignores_case: bool,
    owner_id: Option<i64>,
}

#[derive(FromRow)]
struct Tag {
    #[sqlx(flatten)]
    label: Label,
    color: String,
    is_inbox_tag: bool,
    parent_id: Option<i64>,
}

#[derive(FromRow)]
struct StoragePath {
    #[sqlx(flatten)]
    label: Label,
    path: String,
}

#[derive(FromRow)]
struct CustomField {
    id: i64,
    name: String,
    data_type: String,
    extra_data: Option<String>,
    created_at: i64,
}

#[derive(FromRow)]
struct SavedView {
    id: i64,
    name: String,
    icon: String,
    sort_field: Option<String>,
    sort_reverse: bool,
    page_size: Option<i32>,
    display_mode: Option<String>,
    display_fields: Option<String>,
    owner_id: Option<i64>,
}

#[derive(FromRow)]
struct Rule {
    saved_view_id: i64,
    rule_type: i32,
    value: Option<String>,
}

#[derive(FromRow)]
struct Template {
    #[sqlx(flatten)]
    label: Label,
    source_width: i32,
    source_height: i32,
    sample_document_id: Option<i64>,
    is_enabled: bool,
    combine_formats: String,
    created_at: i64,
    modified_at: i64,
}

#[derive(FromRow)]
struct Zone {
    id: i64,
    template_id: i64,
    name: String,
    target: String,
    custom_field_id: Option<i64>,
    page: Option<i32>,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    source_width: Option<i32>,
    source_height: Option<i32>,
    ocr_language: String,
    transform: String,
    date_format: String,
    validation_regex: String,
    position: i32,
}

type Fields = Vec<(&'static str, Field)>;

impl Label {
    fn fields(self) -> Fields {
        Vec::from(fields! {
            "owner": self.owner_id,
            "name": self.name,
            "match": self.match_text,
            "matching_algorithm": self.match_algorithm,
            "is_insensitive": self.match_ignores_case,
        })
    }
}

impl Records<'_> {
    pub(super) async fn labels(&mut self) -> Result<(), Error> {
        for (table, model) in [
            ("depaper_correspondents", "documents.correspondent"),
            ("depaper_document_types", "documents.documenttype"),
        ] {
            let sql = format!("SELECT * FROM {table} ORDER BY id");
            self.each(&sql, |out, label: Label| {
                out.add(&Record::new(model, label.id, label.fields()))
            })
            .await?;
        }
        let sql = "SELECT * FROM depaper_tags ORDER BY id";
        self.each(sql, |out, tag: Tag| {
            let id = tag.label.id;
            let mut fields = tag.label.fields();
            fields.extend(fields! {
                "color": tag.color,
                "is_inbox_tag": tag.is_inbox_tag,
                "tn_parent": tag.parent_id,
            });
            out.add(&Record::new("documents.tag", id, fields))
        })
        .await?;
        let sql = "SELECT * FROM depaper_storage_paths ORDER BY id";
        self.each(sql, |out, path: StoragePath| {
            let id = path.label.id;
            let mut fields = path.label.fields();
            fields.extend(fields! { "path": path.path });
            out.add(&Record::new("documents.storagepath", id, fields))
        })
        .await
    }

    pub(super) async fn custom_fields(&mut self) -> Result<(), Error> {
        let sql = "SELECT * FROM depaper_custom_fields ORDER BY id";
        self.each(sql, |out, field: CustomField| {
            let mut fields = Vec::from(fields! {
                "created": time(field.created_at),
                "name": field.name,
                "data_type": field.data_type,
            });
            fields.push(("extra_data", Field::stored(field.extra_data)));
            out.add(&Record::new("documents.customfield", field.id, fields))
        })
        .await
    }

    pub(super) async fn saved_views(&mut self) -> Result<(), Error> {
        let sql = "SELECT * FROM depaper_saved_views ORDER BY id";
        self.each(sql, |out, view: SavedView| {
            let mut fields = Vec::from(fields! {
                "owner": view.owner_id,
                "name": view.name,
                "icon": view.icon,
                "sort_field": view.sort_field,
                "sort_reverse": view.sort_reverse,
                "page_size": view.page_size,
                "display_mode": view.display_mode,
            });
            fields.push(("display_fields", Field::stored(view.display_fields)));
            out.add(&Record::new("documents.savedview", view.id, fields))
        })
        .await?;
        // A rule has no number of its own here. The order of the numbers is the one of the
        // rules.
        let sql = "SELECT * FROM depaper_saved_view_rules ORDER BY saved_view_id, position";
        let mut number = 0;
        self.each(sql, |out, rule: Rule| {
            number += 1;
            let fields = fields! {
                "saved_view": rule.saved_view_id,
                "rule_type": rule.rule_type,
                "value": rule.value,
            };
            let model = "documents.savedviewfilterrule";
            out.add(&Record::new(model, number, fields))
        })
        .await
    }

    pub(super) async fn ocr_templates(&mut self) -> Result<(), Error> {
        let sql = "SELECT * FROM depaper_ocr_templates ORDER BY id";
        self.each(sql, |out, template: Template| {
            let id = template.label.id;
            let mut fields = template.label.fields();
            fields.extend(fields! {
                "source_width": template.source_width,
                "source_height": template.source_height,
                "sample_document": template.sample_document_id,
                "enabled": template.is_enabled,
            });
            let formats = Field::stored(Some(template.combine_formats));
            fields.push(("combine_formats", formats));
            fields.extend(fields! {
                "created": time(template.created_at),
                "updated": time(template.modified_at),
            });
            out.add(&Record::new("documents.ocrtemplate", id, fields))
        })
        .await?;
        let sql = "SELECT * FROM depaper_ocr_zones ORDER BY id";
        self.each(sql, |out, zone: Zone| {
            let fields = fields! {
                "template": zone.template_id,
                "name": zone.name,
                "target": zone.target,
                "custom_field": zone.custom_field_id,
                "page": zone.page,
                "x": zone.x,
                "y": zone.y,
                "width": zone.width,
                "height": zone.height,
                "zone_source_width": zone.source_width,
                "zone_source_height": zone.source_height,
                "ocr_language": zone.ocr_language,
                "transform": zone.transform,
                "date_format": zone.date_format,
                "validation_regex": zone.validation_regex,
                "order": zone.position,
            };
            out.add(&Record::new("documents.ocrtemplatezone", zone.id, fields))
        })
        .await
    }
}
