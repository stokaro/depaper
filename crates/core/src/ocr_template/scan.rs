//! Draw each requested page once. Leave the database free during optical
//! recognition and discard the page before opening the next one.
use std::collections::BTreeMap;
use std::path::Path;

use depaper_matching::{Limit, Runner};
use depaper_processing::{
    Languages, Processor, Source, Stop, ZoneArea, ZonePage, ZoneReader, processor,
};

use super::reading::{Recognized, ZoneText, assemble};
use super::{OcrTemplate, OcrZone};
use crate::document::custom_field::read_fields;
use crate::{Error, Imports};

impl OcrTemplate {
    /// Read candidate values from the importer's own files. The archive, if
    /// present, represents the pages shown to the reader. A caller applying
    /// these results must recheck the fields, rights and serial number.
    pub async fn read_zones(
        &self,
        imports: &Imports,
        original: &Path,
        mime_type: &str,
        archive: Option<&Path>,
        stop: &Stop,
    ) -> Result<Recognized, Error> {
        let (file, source) = if let Some(pdf) = archive {
            (pdf, Source::Pdf)
        } else {
            match processor(mime_type, false) {
                Some(Processor::Depaper(source @ (Source::Pdf | Source::Picture))) => {
                    (original, source)
                }
                _ => return Ok(Recognized::default()),
            }
        };
        let fields = {
            let ids: Vec<_> = self
                .zones
                .iter()
                .filter_map(|z| z.custom_field_id)
                .collect();
            let mut connection = imports.archive().database().connection().await?;
            read_fields(&mut connection, &ids).await?
        };
        let pixels = imports.current_settings().await?.pixel_limit();
        let stop = stop.clone();
        let file = file.to_owned();
        let form = self.clone();
        let worker = imports.clone();
        let order = imports.settings().printed_dates.in_text.order();
        let read = imports
            .with_files(move || {
                let mut readings = Vec::with_capacity(form.zones.len());
                readings.resize_with(form.zones.len(), ZoneText::default);
                let mut pages = BTreeMap::<i32, Vec<usize>>::new();
                for (index, zone) in form.zones.iter().enumerate() {
                    pages.entry(zone.page.unwrap_or(1)).or_default().push(index);
                }
                let limit = Limit::new(worker.settings().expression_time);
                let runner = Runner::new(worker.own_program().to_owned(), limit, stop.clone());
                let size = (form.source_width, form.source_height);
                for (number, indices) in pages {
                    if stop.is_stopped() {
                        return Recognized::default();
                    }
                    let page = worker
                        .processing()
                        .zone_page(&file, source, number, pixels, &stop);
                    let Ok(page) = page else {
                        tracing::warn!(
                            template = form.label.id,
                            page = number,
                            "could not draw a page for OCR"
                        );
                        continue;
                    };
                    for index in indices {
                        if stop.is_stopped() {
                            return Recognized::default();
                        }
                        let zone = &form.zones[index];
                        if let Some(text) = zone.read_from(&page, Some(size), &stop) {
                            readings[index] = zone.read_text(&text, order, &runner);
                        } else {
                            tracing::warn!(
                                template = form.label.id,
                                zone = zone.id,
                                "could not read an OCR zone"
                            );
                        }
                    }
                }
                if stop.is_stopped() {
                    return Recognized::default();
                }
                assemble(&form.zones, &readings, &form.formats(), &fields, order)
            })
            .await;
        Ok(read)
    }
}

impl OcrZone {
    pub(super) fn read_from(
        &self,
        page: &ZonePage<'_>,
        size: Option<(i32, i32)>,
        stop: &Stop,
    ) -> Option<String> {
        let reader = if self.transform == "qr_code" {
            ZoneReader::Barcode
        } else {
            ZoneReader::Text(Languages::parse(&self.ocr_language).ok()?)
        };
        let area = ZoneArea {
            x: self.x.try_into().ok()?,
            y: self.y.try_into().ok()?,
            width: self.width.try_into().ok()?,
            height: self.height.try_into().ok()?,
            source_width: self
                .source_width
                .or(size.map(|s| s.0))
                .map(u32::try_from)
                .transpose()
                .ok()?,
            source_height: self
                .source_height
                .or(size.map(|s| s.1))
                .map(u32::try_from)
                .transpose()
                .ok()?,
        };
        page.read(area, reader, stop).ok().flatten()
    }
}
