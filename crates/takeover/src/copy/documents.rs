use std::collections::{HashMap, HashSet};

use depaper_database::sea_query::Value;
use depaper_database::{PathColumn, folded, folded_value, sort_key};
use time::Date;
use time::macros::format_description;

use super::labels::Position;
use super::{Copy, Known, Links, Trash, row};
use crate::Error;
use crate::old::{
    Barcode, Bundle, BundleDocument, Document, DocumentTag, FieldValue, File, Note, ShareLink,
    Version,
};
use crate::portion::Portion;

/// What the rows of the versions say about one document.
#[derive(Default)]
struct Versions {
    current_file: i64,
    last_number: i64,
}

/// The place of a file in its document.
struct Place {
    number: i64,
    /// Set if this version alone is in the trash.
    deleted_at: Option<i64>,
}

impl Copy<'_, '_> {
    pub async fn documents(&mut self) -> Result<(), Error> {
        let mut rows = self.all::<Version>("ORDER BY id").await?;
        self.find_deleted_alone(&mut rows).await?;
        let (mut documents, places) = arrange(&mut self.known, rows);
        for (document, last) in self.last_versions().await? {
            if let Some(versions) = documents.get_mut(&document) {
                versions.last_number = versions.last_number.max(last);
            }
        }

        // The numbers and dates of all documents come first, because the files
        // refer to them.
        self.each("ORDER BY id", |known, portion, old: Document| {
            let Some(versions) = documents.get(&old.id) else {
                return Ok(());
            };
            portion.add(
                "depaper_documents",
                row! {
                    id: old.id,
                    title_fold: folded(&old.title),
                    title_sort: sort_key(&old.title),
                    title: old.title,
                    created: date("documents_document.created", old.id, &old.created)?,
                    added_at: old.added,
                    modified_at: old.modified,
                    deleted_at: old.deleted_at,
                    correspondent_id: known.reference("correspondent", old.correspondent_id),
                    document_type_id: known.reference("document_type", old.document_type_id),
                    storage_path_id: known.reference("storage_path", old.storage_path_id),
                    owner_id: known.reference("user", old.owner_id),
                    archive_serial_number: old.archive_serial_number,
                    current_file_id: versions.current_file,
                    last_version_number: versions.last_number,
                },
            );
            Ok(())
        })
        .await?;
        self.each("ORDER BY id", |known, portion, file: File| {
            let place = &places[&file.id];
            let paths = [
                PathColumn::Original.values(file.filename.as_deref()),
                PathColumn::Archive.values(file.archive_filename.as_deref()),
            ];
            let row = row! {
                id: file.id,
                document_id: known.files[&file.id],
                version_number: place.number,
                version_label: file.version_label,
                added_at: file.added,
                deleted_at: place.deleted_at,
                mime_type: file.mime_type,
                checksum: file.checksum,
                page_count: file.page_count,
                original_name_fold: file.original_filename.as_deref().map(folded),
                original_name: file.original_filename,
                archive_checksum: file.archive_checksum,
                character_count: file.content.chars().count() as i64,
            };
            let row = row.into_iter().chain(paths.into_iter().flatten());
            portion.add("depaper_document_files", row);
            portion.add(
                "depaper_document_texts",
                row! {
                    file_id: file.id,
                    content_fold: folded(&file.content),
                    content: file.content,
                },
            );
            Ok(())
        })
        .await?;
        let mut position = Position::default();
        self.each(
            "ORDER BY document_id, id",
            |known, portion, code: Barcode| {
                if known.files.contains_key(&code.document_id) {
                    portion.add(
                        "depaper_document_barcodes",
                        row! {
                            file_id: code.document_id,
                            position: position.next(code.document_id),
                            page: code.page,
                            value: code.value,
                            format: code.format,
                        },
                    );
                } else {
                    known.leave_out("barcodes without a document");
                }
                Ok(())
            },
        )
        .await?;
        self.each("ORDER BY id", |known, portion, link: DocumentTag| {
            match known.document(link.document_id) {
                Some((document, None)) if known.has("tag", link.tag_id) => portion.add(
                    "depaper_document_tags",
                    row! { document_id: document, tag_id: link.tag_id, },
                ),
                Some((_, Some(_))) => {
                    known.leave_out("tags of single versions, which paperless-ngx does not show")
                }
                _ => known
                    .leave_out("tags of documents, where the document or the tag does not exist"),
            }
            Ok(())
        })
        .await?;
        self.each("ORDER BY id", add_value).await?;
        self.links().await?;
        self.each("ORDER BY id", |known, portion, note: Note| {
            let id = note.document_id.unwrap_or_default();
            let Some((document, file)) = known.document(id) else {
                known.leave_out("notes without a document");
                return Ok(());
            };
            if known.is_deleted_alone(id, note.deleted_at, note.transaction_id.as_deref()) {
                known.leave_out("deleted notes");
                return Ok(());
            }
            known.add("note", note.id);
            portion.add(
                "depaper_notes",
                row! {
                    id: note.id,
                    document_id: document,
                    file_id: file,
                    author_id: known.reference("user", note.user_id),
                    created_at: note.created,
                    format: note.format,
                    content: note.note,
                },
            );
            Ok(())
        })
        .await
    }

    pub async fn share_links(&mut self) -> Result<(), Error> {
        let credentials = self.credentials;
        let first = self.links_to_first_file().await?;
        self.each("ORDER BY id", |known, portion, link: ShareLink| {
            let id = link.document_id;
            let Some((document, file)) = known.document(id) else {
                known.leave_out("share links without a document");
                return Ok(());
            };
            if known.is_deleted_alone(id, link.deleted_at, link.transaction_id.as_deref()) {
                known.leave_out("deleted share links");
                return Ok(());
            }
            known.add("share_link", link.id);
            let file = file.or_else(|| first.contains(&link.id).then_some(document));
            portion.add(
                "depaper_share_links",
                row! {
                    id: link.id,
                    document_id: document,
                    file_id: file,
                    slug: credentials.open("documents.sharelink",link.id,"slug",link.slug)?,
                    file_version: link.file_version,
                    created_at: link.created,
                    expires_at: link.expiration,
                    owner_id: known.owner_or_superuser(link.owner_id),
                },
            );
            Ok(())
        })
        .await?;
        // Keep evidence of dangling references until the ZIP has been checked.
        // Foreign keys in Depaper cannot preserve those references.
        let members = self.all::<BundleDocument>("ORDER BY id").await?;
        let missing: HashSet<_> = members
            .iter()
            .filter(|member| !self.known.files.contains_key(&member.document_id))
            .map(|member| member.bundle_id)
            .collect();
        self.each("ORDER BY id", |known, portion, bundle: Bundle| {
            known.add("share_link_bundle", bundle.id);
            let last_error = if missing.contains(&bundle.id) && bundle.status == "ready" {
                Some(crate::bundles::MISSING.to_owned())
            } else {
                bundle.last_error
            };
            portion.add(
                "depaper_share_link_bundles",
                row! {
                    id: bundle.id,
                    slug: credentials.open("documents.sharelinkbundle",bundle.id,"slug",bundle.slug)?,
                    packing: 0_i64,
                    file_checksum: Option::<String>::None,
                    packed_files: Option::<String>::None,
                    file_version: bundle.file_version,
                    created_at: bundle.created,
                    expires_at: bundle.expiration,
                    status: bundle.status,
                    size_bytes: bundle.size_bytes,
                    last_error: last_error,
                    file_path: Some(credentials.open("documents.sharelinkbundle",bundle.id,"file_path",bundle.file_path)?).filter(|path| !path.is_empty()),
                    built_at: bundle.built_at,
                    owner_id: known.owner_or_superuser(bundle.owner_id),
                },
            );
            Ok(())
        })
        .await?;
        let mut position = Position::default();
        self.each(
            "ORDER BY sharelinkbundle_id, id",
            |known, portion, link: BundleDocument| {
                match known.document(link.document_id) {
                    Some((document, file)) if known.has("share_link_bundle", link.bundle_id) => {
                        portion.add(
                            "depaper_share_link_bundle_documents",
                            row! {
                                bundle_id: link.bundle_id,
                                position: position.next(link.bundle_id),
                                document_id: document,
                                file_id: file,
                            },
                        );
                    }
                    _ => known.leave_out("documents of share link bundles that do not exist"),
                }
                Ok(())
            },
        )
        .await
    }

    /// The other side of a link to a version is at the version, so the links of
    /// a document and of its versions belong together.
    async fn links(&mut self) -> Result<(), Error> {
        let mut portion = Portion::default();
        for ((document, field), links) in std::mem::take(&mut self.known.links) {
            portion.add(
                "depaper_custom_field_values",
                values(
                    document,
                    field,
                    links.added_at,
                    Values {
                        is_empty: links.documents.is_none(),
                        ..Values::default()
                    },
                ),
            );
            let mut seen = HashSet::new();
            for linked in links.documents.unwrap_or_default() {
                let Some((linked, version)) = self.known.document(linked) else {
                    self.known.leave_out("links to documents that do not exist");
                    continue;
                };
                if version.is_some() {
                    if linked == document {
                        self.known
                            .leave_out("links of a document to its own versions");
                        continue;
                    }
                    self.known
                        .change("links to a version of a document, which name the document now");
                }
                let position = i64::try_from(seen.len()).expect("a list in memory");
                if seen.insert(linked) {
                    portion.add(
                        "depaper_document_links",
                        row! {
                            document_id: document,
                            field_id: field,
                            linked_document_id: linked,
                            position: position,
                        },
                    );
                }
            }
            if portion.is_full() {
                self.writer.write(std::mem::take(&mut portion)).await?;
            }
        }
        self.writer.write(portion).await
    }
}

/// Finds out which rows are documents and which ones are later versions.
fn arrange(known: &mut Known, rows: Vec<Version>) -> (HashMap<i64, Versions>, HashMap<i64, Place>) {
    let first: HashSet<i64> = rows
        .iter()
        .filter(|row| row.root_document_id.is_none())
        .map(|row| row.id)
        .collect();
    let mut documents: HashMap<i64, Versions> = HashMap::new();
    let mut places = HashMap::new();
    let mut later = Vec::new();
    for row in rows {
        if let Some(deleted_at) = row.deleted_at {
            let trash = Trash {
                deleted_at,
                transaction_id: row.transaction_id.clone(),
            };
            known.trash.insert(row.id, trash);
        }
        // A version of a missing document becomes a document, so that nothing
        // gets lost.
        if let Some(root) = row.root_document_id.filter(|root| first.contains(root)) {
            later.push((root, row));
            continue;
        }
        known.add("document", row.id);
        known.files.insert(row.id, row.id);
        documents.insert(
            row.id,
            Versions {
                current_file: row.id,
                last_number: 0,
            },
        );
        places.insert(
            row.id,
            Place {
                number: 0,
                deleted_at: None,
            },
        );
    }
    // The rows without a number are newer than those with one.
    later.sort_by_key(|(root, row)| (*root, row.version_index.unwrap_or(i64::MAX), row.id));
    for (root, row) in later {
        let versions = documents.get_mut(&root).expect("the first pass added it");
        let number = row.version_index.unwrap_or(0).max(versions.last_number + 1);
        versions.last_number = number;
        let alone = known.is_deleted_alone(root, row.deleted_at, row.transaction_id.as_deref());
        if !alone {
            versions.current_file = row.id;
        }
        known.files.insert(row.id, root);
        places.insert(
            row.id,
            Place {
                number,
                deleted_at: row.deleted_at.filter(|_| alone),
            },
        );
    }
    (documents, places)
}

/// The columns of a value. The type of the field decides which one is set.
#[derive(Default)]
struct Values {
    text: Option<String>,
    folded: Option<(String, String)>,
    number: Option<f64>,
    day: Option<Date>,
    boolean: Option<bool>,
    is_empty: bool,
}

fn values(document: i64, field: i64, added_at: i64, values: Values) -> [(&'static str, Value); 10] {
    let (fold, sort) = values.folded.unzip();
    row! {
        document_id: document,
        field_id: field,
        added_at: added_at,
        is_empty: values.is_empty,
        text_fold: fold,
        text_sort: sort,
        text_value: values.text,
        number_value: values.number,
        date_value: values.day,
        boolean_value: values.boolean,
    }
}

fn add_value(known: &mut Known, portion: &mut Portion, old: FieldValue) -> Result<(), Error> {
    let field = old.field_id;
    let place = known.document(old.document_id);
    let document = place.map_or(old.document_id, |(document, _)| document);
    // The history needs also the deleted ones.
    known.values.insert(old.id, (document, field));
    let Some((_, data_type)) = known.fields.get(&field).cloned() else {
        known.leave_out("values without a custom field");
        return Ok(());
    };
    let Some((_, version)) = place else {
        known.leave_out("custom field values without a document");
        return Ok(());
    };
    let deletion = old.transaction_id.as_deref();
    if known.is_deleted_alone(old.document_id, old.deleted_at, deletion) {
        known.leave_out("deleted custom field values");
        return Ok(());
    }
    if data_type == "documentlink" {
        let list = old.value_document_ids.filter(|list| list != "null");
        let mut list = list.map(|list| numbers(known, &list));
        if let (Some(list), Some(_)) = (&mut list, version) {
            // The document would have a link to itself.
            list.retain(|id| {
                known
                    .document(*id)
                    .is_none_or(|(linked, _)| linked != document)
            });
        }
        let links = known.links.entry((document, field)).or_insert(Links {
            added_at: old.created,
            documents: None,
        });
        if let Some(list) = list {
            links.documents.get_or_insert_default().extend(list);
        }
        return Ok(());
    }
    if version.is_some() {
        known
            .leave_out("custom field values of single versions, which paperless-ngx does not show");
        return Ok(());
    }
    // A field keeps old values of another type when its type changes. Only the
    // column of the type counts.
    let mut new = Values::default();
    match data_type.as_str() {
        "string" => new.text = old.value_text,
        "longtext" => new.text = old.value_long_text,
        "url" => new.text = old.value_url,
        "select" => new.text = old.value_select,
        "monetary" => {
            new.text = old.value_monetary;
            // The amount can follow the short name of a currency.
            new.number = new.text.as_deref().and_then(|text| {
                let is_letter = |letter: char| letter.is_ascii_alphabetic();
                text.trim_start_matches(is_letter).parse::<f64>().ok()
            });
        }
        #[expect(clippy::cast_precision_loss, reason = "the old column has 32 bits")]
        "integer" => new.number = old.value_int.map(|value| value as f64),
        "float" => new.number = old.value_float,
        "date" => {
            let place = "documents_customfieldinstance.value_date";
            let day = old.value_date.map(|value| date(place, old.id, &value));
            new.day = day.transpose()?;
        }
        "boolean" => new.boolean = old.value_bool,
        _ => {
            known.leave_out("custom field values of an unknown type");
            return Ok(());
        }
    }
    let text = new.text.as_deref();
    new.folded = text.and_then(|text| folded_value(&data_type, text));
    new.is_empty =
        new.text.is_none() && new.number.is_none() && new.day.is_none() && new.boolean.is_none();
    let row = values(document, field, old.created, new);
    portion.add("depaper_custom_field_values", row);
    Ok(())
}

fn date(column: &str, id: i64, text: &str) -> Result<Date, Error> {
    let format = format_description!("[year]-[month]-[day]");
    Date::parse(text, format).map_err(|_| Error::Value {
        what: "a date".into(),
        place: format!("{column} of the row {id}"),
    })
}

/// The numbers in a JSON list.
fn numbers(known: &mut Known, json: &str) -> Vec<i64> {
    let list = serde_json::from_str::<Vec<serde_json::Value>>(json);
    let Ok(list) = list else {
        known.leave_out("lists of links between documents that are not readable");
        return Vec::new();
    };
    let numbers = list.iter().filter_map(|item| {
        let number = item.as_i64().or_else(|| item.as_str()?.parse().ok());
        if number.is_none() {
            known.leave_out("links to documents that are not a number");
        }
        number
    });
    numbers.collect()
}
