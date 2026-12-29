//! Documents with everything that belongs to them.
//!
//! The contract has one kind of record for a document and for its later versions. The first
//! file has the number of the document, and each later one has a number of its own.

use std::collections::HashMap;
use std::ops::RangeInclusive;

use depaper_database::FromRow;
use depaper_storage::{Folder, default_name, extension};
use time::Date;
use uuid::Uuid;

use super::names::{Names, Stem};
use super::record::{Field, Pair, Record, day, fields, optional_time, time};
use super::{FileToCopy, Out, Records, known};
use crate::Error;
use crate::document::stored::{file_name, is_lost};

/// The records that belong to single documents, by the number in their field `document`.
type OfDocuments = HashMap<i64, Vec<Record>>;

#[derive(FromRow)]
struct Row {
    id: i64,
    document_id: i64,
    version_number: i32,
    version_label: Option<String>,
    file_added_at: i64,
    file_deleted_at: Option<i64>,
    mime_type: String,
    mail_layout: Option<i32>,
    checksum: String,
    page_count: Option<i32>,
    original_name: Option<String>,
    original_path: Option<String>,
    archive_path: Option<String>,
    archive_checksum: Option<String>,
    has_own_thumbnail: bool,
    lost_files: Option<String>,
    title: String,
    created: Date,
    added_at: i64,
    modified_at: i64,
    deleted_at: Option<i64>,
    correspondent_id: Option<i64>,
    correspondent: Option<String>,
    document_type_id: Option<i64>,
    storage_path_id: Option<i64>,
    owner_id: Option<i64>,
    archive_serial_number: Option<i64>,
    last_version_number: i32,
    content: Option<String>,
}

#[derive(FromRow)]
struct Value {
    document_id: i64,
    field_id: i64,
    added_at: i64,
    is_empty: bool,
    text_value: Option<String>,
    number_value: Option<f64>,
    date_value: Option<Date>,
    boolean_value: Option<bool>,
    deleted_at: Option<i64>,
}

#[derive(FromRow)]
struct Barcode {
    file_id: i64,
    page: i32,
    value: String,
    format: String,
}

#[derive(FromRow)]
struct Note {
    id: i64,
    document_id: i64,
    file_id: Option<i64>,
    author_id: Option<i64>,
    created_at: i64,
    format: String,
    content: String,
    deleted_at: Option<i64>,
}

#[derive(FromRow)]
struct ShareLink {
    id: i64,
    document_id: i64,
    file_id: Option<i64>,
    slug: String,
    file_version: String,
    created_at: i64,
    expires_at: Option<i64>,
    owner_id: Option<i64>,
    deleted_at: Option<i64>,
}

#[derive(FromRow)]
struct Bundle {
    id: i64,
    slug: String,
    file_version: String,
    created_at: i64,
    expires_at: Option<i64>,
    status: String,
    size_bytes: Option<i64>,
    last_error: Option<String>,
    file_path: Option<String>,
    file_checksum: Option<String>,
    built_at: Option<i64>,
    owner_id: Option<i64>,
}

/// What goes into the trash together has one number, and it comes back together. Here it is
/// the one of the document, or of a version that was deleted alone.
fn deletion(id: i64, deleted_at: Option<i64>) -> [Pair; 3] {
    let number = |_| Uuid::from_u128(id.unsigned_abs().into()).to_string();
    fields! {
        "deleted_at": optional_time(deleted_at),
        "restored_at": None::<String>,
        "transaction_id": deleted_at.map(number),
    }
}

/// The amount of a text such as `EUR12.5`, with two places.
fn amount(text: &str) -> Option<String> {
    let number = text.trim_start_matches(|letter: char| letter.is_ascii_alphabetic());
    let (whole, places) = number.split_once('.').unwrap_or((number, ""));
    let is_number = |digits: &str| digits.bytes().all(|digit| digit.is_ascii_digit());
    let digits = whole.strip_prefix('-').unwrap_or(whole);
    let fits = !digits.is_empty() && is_number(digits) && is_number(places) && places.len() <= 2;
    fits.then(|| format!("{whole}.{places:0<2}"))
}

/// The part of a condition for these numbers.
fn between(column: &str, range: Option<&RangeInclusive<i64>>) -> String {
    match range {
        Some(range) => format!("{column} BETWEEN {} AND {}", range.start(), range.end()),
        None => "1 = 1".into(),
    }
}

impl Records<'_> {
    /// Everything that belongs to single documents, in the order of the contract. With a
    /// split manifest, it is in the files of the documents.
    pub(super) async fn field_values(&mut self) -> Result<(), Error> {
        let mut number = 0;
        self.each_value(None, &mut number, |out, _, record| out.add(&record))
            .await
    }

    pub(super) async fn barcodes(&mut self) -> Result<(), Error> {
        let mut number = 0;
        self.each_barcode(None, &mut number, |out, _, record| out.add(&record))
            .await
    }

    pub(super) async fn notes(&mut self) -> Result<(), Error> {
        self.each_note(None, |out, _, record| out.add(&record))
            .await
    }

    async fn each_value(
        &mut self,
        range: Option<&RangeInclusive<i64>>,
        number: &mut i64,
        mut take: impl FnMut(&mut Out<'_>, i64, Record) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let sql = format!(
            "SELECT document_id, field_id, linked_document_id FROM depaper_document_links \
             WHERE {} ORDER BY document_id, field_id, position",
            between("document_id", range)
        );
        let mut links: HashMap<(i64, i64), Vec<i64>> = HashMap::new();
        for (document, field, linked) in self.snapshot.all::<(i64, i64, i64)>(sql).await? {
            links.entry((document, field)).or_default().push(linked);
        }
        let sql = format!(
            "SELECT field_values.*, deleted_at FROM depaper_custom_field_values AS field_values \
             JOIN depaper_documents AS documents ON documents.id = document_id \
             WHERE {} ORDER BY document_id, field_id",
            between("document_id", range)
        );
        self.each(&sql, |out, value: Value| {
            *number += 1;
            let (document, field) = (value.document_id, value.field_id);
            let data_type = out.data_types.get(&field).cloned().unwrap_or_default();
            let linked = links.remove(&(document, field)).unwrap_or_default();
            let linked = (data_type == "documentlink" && !value.is_empty).then_some(linked);
            let text = |name: &str| {
                (data_type == name)
                    .then(|| value.text_value.clone())
                    .flatten()
            };
            let number_of = |name: &str| value.number_value.filter(|_| data_type == name);
            #[expect(clippy::cast_possible_truncation, reason = "it is a whole number")]
            let whole = number_of("integer").map(|number| number as i64);
            let monetary = text("monetary");
            let mut fields = Vec::from(deletion(document, value.deleted_at));
            fields.extend(fields! {
                "created": time(value.added_at),
                "document": document,
                "field": field,
                "value_text": text("string"),
                "value_bool": value.boolean_value,
                "value_url": text("url"),
                "value_date": value.date_value.map(day),
                "value_int": whole,
                "value_float": number_of("float"),
                "value_monetary": monetary.as_deref(),
                "value_monetary_amount": monetary.as_deref().and_then(amount),
                "value_document_ids": linked,
                "value_select": text("select"),
                "value_long_text": text("longtext"),
            });
            let record = Record::new("documents.customfieldinstance", *number, fields);
            take(out, document, record)
        })
        .await
    }

    async fn each_barcode(
        &mut self,
        range: Option<&RangeInclusive<i64>>,
        number: &mut i64,
        mut take: impl FnMut(&mut Out<'_>, i64, Record) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let sql = format!(
            "SELECT * FROM depaper_document_barcodes WHERE {} ORDER BY file_id, position",
            between("file_id", range)
        );
        self.each(&sql, |out, barcode: Barcode| {
            *number += 1;
            let fields = fields! {
                "document": barcode.file_id,
                "page": barcode.page,
                "value": barcode.value,
                "format": barcode.format,
            };
            let record = Record::new("documents.documentbarcode", *number, fields);
            take(out, barcode.file_id, record)
        })
        .await
    }

    async fn each_note(
        &mut self,
        range: Option<&RangeInclusive<i64>>,
        mut take: impl FnMut(&mut Out<'_>, i64, Record) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let sql = format!(
            "SELECT notes.*, deleted_at FROM depaper_notes AS notes \
             JOIN depaper_documents AS documents ON documents.id = document_id \
             WHERE {} OR (file_id IS NULL AND {}) ORDER BY notes.id",
            match range {
                Some(_) => between("file_id", range),
                None => "file_id IS NOT NULL".into(),
            },
            between("document_id", range)
        );
        self.each(&sql, |out, note: Note| {
            let mut fields = Vec::from(deletion(note.document_id, note.deleted_at));
            let of = note.file_id.unwrap_or(note.document_id);
            fields.extend(fields! {
                "note": note.content,
                "format": note.format,
                "created": time(note.created_at),
                "document": of,
                "user": note.author_id,
            });
            take(out, of, Record::new("documents.note", note.id, fields))
        })
        .await
    }

    pub(super) async fn share_links(&mut self) -> Result<(), Error> {
        let sql = "SELECT links.*, deleted_at FROM depaper_share_links AS links \
                   JOIN depaper_documents AS documents ON documents.id = document_id \
                   ORDER BY links.id";
        self.each(sql, |out, link: ShareLink| {
            let mut fields = Vec::from(deletion(link.document_id, link.deleted_at));
            fields.extend(fields! {
                "created": time(link.created_at),
                "expiration": optional_time(link.expires_at),
                "slug": link.slug,
                "document": link.file_id.unwrap_or(link.document_id),
                "file_version": link.file_version,
                "owner": link.owner_id,
            });
            let mut record = Record::new("documents.sharelink", link.id, fields);
            // A later file already has a distinct ID in the document field.
            if link.file_id == Some(link.document_id) {
                record = record.with_own(fields! { "first_file": true });
            }
            out.add(&record)
        })
        .await
    }

    pub(super) async fn bundles(&mut self) -> Result<(), Error> {
        let sql = "SELECT bundle_id, COALESCE(file_id, document_id) \
                   FROM depaper_share_link_bundle_documents ORDER BY bundle_id, position";
        let mut documents = self.lists::<i64>(sql).await?;
        let sql = "SELECT * FROM depaper_share_link_bundles ORDER BY id";
        self.each(sql, |out, bundle: Bundle| {
            let mut fields = Vec::from(fields! {
                "created": time(bundle.created_at),
                "expiration": optional_time(bundle.expires_at),
                "slug": bundle.slug.as_str(),
                "owner": bundle.owner_id,
                "file_version": bundle.file_version,
                "status": bundle.status.as_str(),
                "size_bytes": bundle.size_bytes,
            });
            fields.push(("last_error", Field::stored(bundle.last_error)));
            fields.extend(fields! {
                "file_path": bundle.file_path.as_deref().unwrap_or_default(),
                "built_at": optional_time(bundle.built_at),
                "documents": documents.remove(&bundle.id).unwrap_or_default(),
            });
            let mut record = Record::new("documents.sharelinkbundle", bundle.id, fields);
            if let Some(path) = bundle.file_path.filter(|_| {
                !out.choices.data_only && bundle.file_checksum.is_some() && bundle.status == "ready"
            }) {
                if out.has_file(Folder::ShareLinkBundles, &path) {
                    // The slug grants access. A protected export cannot use it in a path.
                    let name = if out.format == 3 {
                        Names::bundle(&format!("by-id/{}", bundle.id))
                    } else {
                        Names::bundle(&bundle.slug)
                    };
                    record
                        .files
                        .push(("__exported_share_link_bundle_name__", name.clone()));
                    out.copy(FileToCopy {
                        document: None,
                        folder: Folder::ShareLinkBundles,
                        path: Some(path),
                        name,
                        checksum: bundle.file_checksum,
                        owner: bundle.id.to_string(),
                    })?;
                } else {
                    let what = format!("the file of the share link bundle {}", bundle.id);
                    out.tell_missing(&what, Folder::ShareLinkBundles, &path);
                }
            }
            out.add(&record)
        })
        .await
    }

    /// The documents and their versions. One portion of them is in the memory at a time.
    pub(super) async fn documents(&mut self) -> Result<(), Error> {
        let size = self.out.choices.batch_size;
        let (mut last, mut values, mut barcodes) = (0, 0, 0);
        loop {
            let sql = format!(
                "SELECT id FROM depaper_document_files WHERE id > {last} ORDER BY id LIMIT {size}"
            );
            let ids: Vec<(i64,)> = self.snapshot.all(sql).await?;
            let (Some((first,)), Some((end,))) = (ids.first(), ids.last()) else {
                return Ok(());
            };
            let range = *first..=*end;
            last = *end;
            let sql = format!(
                "SELECT document_id, tag_id FROM depaper_document_tags WHERE {} \
                 ORDER BY document_id, tag_id",
                between("document_id", Some(&range))
            );
            let mut tags = self.lists::<i64>(&sql).await?;
            let mut others = OfDocuments::new();
            if self.out.choices.split_manifest {
                let mut take = |_: &mut Out<'_>, document: i64, record| {
                    others.entry(document).or_default().push(record);
                    Ok(())
                };
                let range = Some(&range);
                self.each_note(range, &mut take).await?;
                self.each_value(range, &mut values, &mut take).await?;
                self.each_barcode(range, &mut barcodes, &mut take).await?;
            }
            let sql = format!(
                "SELECT files.id, document_id, version_number, version_label, \
                 files.added_at AS file_added_at, files.deleted_at AS file_deleted_at, \
                 mime_type, mail_layout, checksum, page_count, original_name, original_path, \
                 archive_path, archive_checksum, has_own_thumbnail, lost_files, title, created, \
                 documents.added_at, modified_at, documents.deleted_at, correspondent_id, \
                 correspondents.name AS correspondent, document_type_id, storage_path_id, \
                 documents.owner_id, archive_serial_number, last_version_number, content \
                 FROM depaper_document_files AS files \
                 JOIN depaper_documents AS documents ON documents.id = document_id \
                 LEFT JOIN depaper_correspondents AS correspondents \
                 ON correspondents.id = correspondent_id \
                 LEFT JOIN depaper_document_texts AS texts ON texts.file_id = files.id \
                 WHERE {} ORDER BY files.id",
                between("files.id", Some(&range))
            );
            self.each(&sql, |out, row: Row| {
                let tags = tags.remove(&row.id).unwrap_or_default();
                let others = others.remove(&row.id).unwrap_or_default();
                out.document(row, tags, &others)
            })
            .await?;
        }
    }
}

impl Out<'_> {
    fn document(&mut self, row: Row, tags: Vec<i64>, others: &[Record]) -> Result<(), Error> {
        self.documents += u64::from(row.id == row.document_id);
        let extension = extension(&row.mime_type, false);
        // Without a stored one, a file has its usual name.
        let path = row
            .original_path
            .unwrap_or_else(|| default_name(row.id, &extension));
        let stem = match self.choices.use_filename_format {
            true => Stem::Path(&path),
            false => {
                let correspondent = row.correspondent.as_deref();
                Stem::Name(file_name(row.created, correspondent, &row.title, ""))
            }
        };
        let names = self.names.document(&stem, &extension, &self.choices);
        let is_first = row.id == row.document_id;
        let owner = known::document(row.id, &row.checksum, row.archive_checksum.as_deref());
        let lost = row.lost_files.unwrap_or_default();
        let place = |folder, path: String| (!is_lost(&lost, folder)).then_some(path);
        let mut files = vec![("__exported_file_name__", names.original.clone())];
        let mut to_copy = vec![FileToCopy {
            document: Some(row.id),
            folder: Folder::Originals,
            path: place(Folder::Originals, path.clone()),
            name: names.original,
            checksum: Some(row.checksum.clone()),
            owner: owner.clone(),
        }];
        if !self.choices.no_thumbnail {
            files.push(("__exported_thumbnail_name__", names.thumbnail.clone()));
            let folder = match row.has_own_thumbnail {
                true => Folder::Thumbnails,
                false => Folder::OldThumbnails,
            };
            to_copy.push(FileToCopy {
                document: Some(row.id),
                folder,
                path: place(folder, depaper_storage::thumbnail_name(row.id)),
                name: names.thumbnail,
                checksum: None,
                owner: owner.clone(),
            });
        }
        if let (Some(path), false) = (&row.archive_path, self.choices.no_archive) {
            files.push(("__exported_archive_name__", names.archive.clone()));
            to_copy.push(FileToCopy {
                document: Some(row.id),
                folder: Folder::ArchiveFiles,
                path: place(Folder::ArchiveFiles, path.clone()),
                name: names.archive,
                checksum: row.archive_checksum.clone(),
                owner,
            });
        }
        let deletion = match row.deleted_at {
            None if !is_first => deletion(row.id, row.file_deleted_at),
            deleted_at => deletion(row.document_id, deleted_at),
        };
        let mut own = Vec::new();
        // The document can come back, and this version must stay in the trash then.
        if row.deleted_at.is_some() && row.file_deleted_at.is_some() {
            own.extend(fields! { "deleted_alone_at": optional_time(row.file_deleted_at) });
        }
        if is_first {
            own.extend(fields! { "last_version_number": row.last_version_number });
        }
        if let Some(layout) = row.mail_layout {
            own.extend(fields! { "mail_layout": layout });
        }
        // Everything else belongs to the document as a whole.
        let of_document = |id: Option<i64>| id.filter(|_| is_first);
        let mut fields = Vec::from(deletion);
        fields.extend(fields! {
            "owner": row.owner_id,
            "correspondent": of_document(row.correspondent_id),
            "storage_path": of_document(row.storage_path_id),
            "title": row.title,
            "document_type": of_document(row.document_type_id),
            "content": row.content.unwrap_or_default(),
            "mime_type": row.mime_type,
            "checksum": row.checksum,
            "archive_checksum": row.archive_checksum,
            "page_count": row.page_count,
            "created": day(row.created),
            "modified": time(if is_first { row.modified_at } else { row.file_added_at }),
            "added": time(if is_first { row.added_at } else { row.file_added_at }),
            "filename": path.as_str(),
            "archive_filename": row.archive_path,
            "original_filename": row.original_name,
            "archive_serial_number": of_document(row.archive_serial_number),
            "root_document": (!is_first).then_some(row.document_id),
            "version_index": (!is_first).then_some(row.version_number),
            "version_label": row.version_label,
            "tags": tags,
        });
        let mut record = Record::new("documents.document", row.id, fields).with_own(own);
        record.files = files;
        if !self.choices.data_only {
            for file in to_copy {
                self.copy(file)?;
            }
        }
        if self.choices.split_manifest {
            return self.add_apart(&names.manifest, &record, others);
        }
        self.add(&record)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_amount_has_two_places() {
        for (text, expected) in [
            ("EUR12.50", Some("12.50")),
            ("12.5", Some("12.50")),
            ("USD-7", Some("-7.00")),
            (
                "EUR99999999999999999999.99",
                Some("99999999999999999999.99"),
            ),
            ("EUR", None),
            ("EUR1.234", None),
            ("EUR1,5", None),
            ("-", None),
        ] {
            assert_eq!(amount(text).as_deref(), expected, "{text}");
        }
    }
}
