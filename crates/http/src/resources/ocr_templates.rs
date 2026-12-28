//! The form and all of its zones are one resource.
use depaper_core::{OcrTemplate, OcrTemplateInput, OcrZone, Order};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value};

use super::label;
use crate::api::{Call, EditableResource, Failure, Fields, Filters, Resource};

const TARGETS: [&str; 4] = ["custom_field", "title", "asn", "created"];
const TRANSFORMS: [&str; 8] = [
    "none",
    "strip",
    "uppercase",
    "lowercase",
    "numeric",
    "strip_punctuation",
    "date",
    "qr_code",
];

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "OcrTemplate")]
pub(crate) struct TemplateJson {
    id: i64,
    name: String,
    r#match: String,
    matching_algorithm: i32,
    is_insensitive: bool,
    source_width: i32,
    source_height: i32,
    sample_document: Option<i64>,
    enabled: bool,
    /// Format strings by target name or custom field ID.
    combine_formats: Map<String, Value>,
    #[schemars(extend("format" = "date-time"))]
    created: String,
    #[schemars(extend("format" = "date-time"))]
    updated: String,
    zones: Vec<ZoneJson>,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "OcrZone")]
struct ZoneJson {
    id: i64,
    name: String,
    #[schemars(extend("enum"=TARGETS))]
    target: String,
    custom_field: Option<i64>,
    /// Null and 1 mean the first page, -1 means the last.
    page: Option<i32>,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    zone_source_width: Option<i32>,
    zone_source_height: Option<i32>,
    ocr_language: String,
    #[schemars(extend("enum"=TRANSFORMS))]
    transform: String,
    date_format: String,
    order: i32,
    validation_regex: String,
}

impl From<OcrZone> for ZoneJson {
    fn from(z: OcrZone) -> Self {
        Self {
            id: z.id,
            name: z.name,
            target: z.target,
            custom_field: z.custom_field_id,
            page: z.page,
            x: z.x,
            y: z.y,
            width: z.width,
            height: z.height,
            zone_source_width: z.source_width,
            zone_source_height: z.source_height,
            ocr_language: z.ocr_language,
            transform: z.transform,
            date_format: z.date_format,
            order: z.position,
            validation_regex: z.validation_regex,
        }
    }
}

impl Resource for OcrTemplate {
    const PATHS: [&'static str; 2] = ["ocr_templates/", "ocr_templates/{id}/"];
    type Json = TemplateJson;
    const ORDERS: &'static [(&'static str, Order<Self>)] = &[("name", Self::BY_NAME)];
    const DEFAULT_ORDER: &'static [Order<Self>] = &[Self::BY_NAME];

    fn json(self, call: &Call) -> Result<TemplateJson, Failure> {
        Ok(TemplateJson {
            combine_formats: self.formats(),
            id: self.label.id,
            matching_algorithm: self.label.match_algorithm(),
            name: self.label.name,
            r#match: self.label.match_text,
            is_insensitive: self.label.match_ignores_case,
            source_width: self.source_width,
            source_height: self.source_height,
            sample_document: self.sample_document_id,
            enabled: self.is_enabled,
            created: call.local_time(self.created_at),
            updated: call.local_time(self.modified_at),
            zones: self.zones.into_iter().map(Into::into).collect(),
        })
    }

    fn filters(_: &mut Filters<'_, Self>) {}
}

impl EditableResource for OcrTemplate {
    const CHECKS_CHANGES: bool = true;

    fn expected_fields(&self) -> Map<String, Value> {
        let mut fields = label::expected_fields(&self.label);
        let zones: Vec<ZoneJson> = self.zones.iter().cloned().map(Into::into).collect();
        fields.extend([
            ("zones".into(), serde_json::json!(zones)),
            ("source_width".into(), self.source_width.into()),
            ("source_height".into(), self.source_height.into()),
            ("sample_document".into(), self.sample_document_id.into()),
            ("enabled".into(), self.is_enabled.into()),
            ("combine_formats".into(), Value::Object(self.formats())),
        ]);
        fields
    }

    fn input(fields: &mut Fields<'_>) -> OcrTemplateInput {
        OcrTemplateInput {
            label: label::input_without_automatic(fields),
            source_width: fields
                .field("source_width")
                .required()
                .number_in(1..=i32::MAX),
            source_height: fields
                .field("source_height")
                .required()
                .number_in(1..=i32::MAX),
            sample_document_id: fields.field("sample_document").or_null(|field| field.id()),
            is_enabled: fields.field("enabled").boolean(),
            combine_formats: fields.field("combine_formats").any_object(),
            zones: fields
                .field("zones")
                .about("Replaces every zone. Leave this out to keep the zones and their IDs.")
                .objects(|fields| zone(fields, false)),
        }
    }
}

pub(super) fn zone(fields: &mut Fields<'_>, preview: bool) -> OcrZone {
    let targets = TARGETS.map(|name| (name, name));
    let transforms = TRANSFORMS.map(|name| (name, name));
    let size = 1..=i32::MAX;
    let signed = i32::MIN..=i32::MAX;
    let length = if preview { 2..=i32::MAX } else { size.clone() };
    let name = fields.field("name");
    let name = if preview { name } else { name.required() };
    OcrZone {
        name: name.text(128).unwrap_or_default(),
        target: fields
            .field("target")
            .word(&targets)
            .unwrap_or("custom_field")
            .into(),
        custom_field_id: fields
            .field("custom_field")
            .or_null(|field| field.id())
            .flatten(),
        page: fields
            .field("page")
            .or_null(|field| field.number_in(signed.clone()))
            .flatten(),
        x: coordinate(fields, "x", preview),
        y: coordinate(fields, "y", preview),
        width: fields
            .field("width")
            .required()
            .number_in(length.clone())
            .unwrap_or_default(),
        height: fields
            .field("height")
            .required()
            .number_in(length)
            .unwrap_or_default(),
        source_width: fields
            .field("zone_source_width")
            .or_null(|field| field.number_in(size.clone()))
            .flatten(),
        source_height: fields
            .field("zone_source_height")
            .or_null(|field| field.number_in(size))
            .flatten(),
        ocr_language: fields
            .field("ocr_language")
            .text_or_empty(32)
            .unwrap_or_else(|| "eng".into()),
        transform: fields
            .field("transform")
            .word(&transforms)
            .unwrap_or("strip")
            .into(),
        date_format: fields
            .field("date_format")
            .text_or_empty(64)
            .unwrap_or_default(),
        validation_regex: fields
            .field("validation_regex")
            .text_or_empty(256)
            .unwrap_or_default(),
        position: fields.field("order").number_in(signed).unwrap_or_default(),
        ..OcrZone::default()
    }
}

fn coordinate(fields: &mut Fields<'_>, name: &'static str, preview: bool) -> i32 {
    let field = fields.field(name);
    let field = if preview { field } else { field.required() };
    field.number_in(0..=i32::MAX).unwrap_or_default()
}
