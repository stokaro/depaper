//! The installation itself, its configuration and the history of changes.

use std::collections::HashMap;

use depaper_database::FromRow;
use depaper_storage::Folder;

use super::accounts::model;
use super::record::{Field, Record, fields, time};
use super::{FileToCopy, Records};
use crate::Error;
use crate::configuration::{CONFIGURATION, Form};

/// Where the logo is in the configuration.
const LOGO: &str = "logo/";

#[derive(FromRow)]
struct Entry {
    id: i64,
    object_kind: String,
    object_id: i64,
    document_id: Option<i64>,
    field_id: Option<i64>,
    action: String,
    recorded_at: i64,
    actor_id: Option<i64>,
    remote_address: Option<String>,
    changes: String,
}

impl Records<'_> {
    /// The first record of each export. The reference refuses a type that it does not know, so
    /// it cannot take an export of Depaper for its own.
    pub(super) async fn installation(&mut self) -> Result<(), Error> {
        let sql = "SELECT id, last_document_id FROM depaper_installation ORDER BY id";
        let (_, last) = self
            .snapshot
            .all::<(i64, i64)>(sql.into())
            .await?
            .pop()
            .unwrap_or_default();
        #[derive(FromRow)]
        struct Source {
            storage_id: String,
            checksum: String,
            sender_id: Option<i64>,
            parts: i32,
            scan_input: String,
            trigger_source: String,
            status: String,
            created_at: i64,
            finished_at: Option<i64>,
        }
        let sql = "SELECT s.storage_id,s.checksum,s.sender_id,s.parts,t.input AS scan_input, \
                   t.trigger_source,t.status,t.created_at,t.finished_at FROM depaper_scan_sources s \
                   JOIN depaper_tasks t ON t.id=s.task_id ORDER BY s.storage_id";
        let mut scans = Vec::new();
        self.each(sql, |out, source: Source| {
            let input: serde_json::Value =
                serde_json::from_str(&source.scan_input).unwrap_or_default();
            let name = input["filename"].as_str().unwrap_or("scan");
            let key = source.storage_id;
            if !out.choices.data_only {
                out.copy(FileToCopy {
                    document: None,
                    folder: Folder::ScanSources,
                    path: Some(key.clone()),
                    name: format!("scan_sources/{key}"),
                    checksum: Some(source.checksum.clone()),
                    owner: key.clone(),
                })?;
            }
            scans.push(serde_json::json!({
                "storage_id":key,"filename":name,"sender_id":source.sender_id,
                "checksum":source.checksum,"parts":source.parts,"complete":source.status=="success",
                "created_at":source.created_at,"finished_at":source.finished_at,"trigger_source":source.trigger_source
            }));
            Ok(())
        })
        .await?;
        if !scans.is_empty() && self.out.format == 1 {
            self.out.format = 2;
        }
        let mut fields = fields! {
            "format": self.out.format,
            "version": self.out.version,
            // No later document may get the number of one that is gone.
            "last_document_id": last,
        }
        .to_vec();
        if !scans.is_empty() {
            fields.push(("scan_sources", Field::from(serde_json::Value::Array(scans))));
        }
        self.out
            .add(&Record::new("depaper.installation", 1, fields))
    }

    pub(super) async fn configuration(&mut self) -> Result<(), Error> {
        let sql = "SELECT name, value FROM depaper_configuration";
        let saved: Vec<(String, String)> = self.snapshot.all(sql.into()).await?;
        let mut saved: HashMap<_, _> = saved.into_iter().collect();
        let logo = saved.get("app_logo").cloned();
        let mut fields = Vec::new();
        for (name, form) in CONFIGURATION {
            let value = saved.remove(name);
            self.out.has_secrets |= form == Form::Secret && value.is_some();
            let value = match value {
                Some(stored) if form == Form::Secret && crate::secret::is_sealed(&stored) => self
                    .out
                    .secret(&stored, &crate::configuration::key_place(name), name),
                other => other,
            };
            fields.push((name, Field::stored(value)));
        }
        let mut record = Record::new("paperless.applicationconfiguration", 1, fields);
        let logo = logo.and_then(|text| serde_json::from_str::<String>(&text).ok());
        let logo = logo.as_deref().and_then(|path| path.strip_prefix(LOGO));
        if let (Some(path), false) = (logo, self.out.choices.data_only) {
            if self.out.has_file(Folder::Logo, path) {
                let name = self.out.names.logo(path);
                record.files.push(("__exported_logo_name__", name.clone()));
                self.out.copy(FileToCopy {
                    document: None,
                    folder: Folder::Logo,
                    path: Some(path.into()),
                    name,
                    checksum: None,
                    owner: "1".into(),
                })?;
            } else {
                self.out.tell_missing("the logo", Folder::Logo, path);
            }
        }
        self.out.add(&record)
    }

    pub(super) async fn history(&mut self) -> Result<(), Error> {
        let sql = "SELECT * FROM depaper_history_entries ORDER BY id";
        self.each(sql, |out, entry: Entry| {
            let kind = model(&entry.object_kind);
            let action = match entry.action.as_str() {
                "create" => 0,
                "update" => 1,
                "delete" => 2,
                _ => 3,
            };
            let mut fields = Vec::from(fields! {
                "content_type": kind.and_then(|kind| out.numbers.kind(kind)),
                "object_pk": entry.object_id.to_string(),
                "object_id": entry.object_id,
                "object_repr": "",
                "serialized_data": None::<String>,
                "action": action,
                "changes_text": "",
            });
            fields.push(("changes", Field::stored(Some(entry.changes))));
            fields.extend(fields! {
                "actor": entry.actor_id,
                "cid": None::<String>,
                "remote_addr": entry.remote_address,
                "remote_port": None::<i64>,
                "timestamp": time(entry.recorded_at),
                "additional_data": None::<String>,
                "actor_email": None::<String>,
            });
            let mut record = Record::new("auditlog.logentry", entry.id, fields);
            if entry.object_kind != "document" || entry.document_id != Some(entry.object_id) {
                record = record.with_own(fields! {
                    "object_kind": entry.object_kind,
                    "document": entry.document_id,
                    "field": entry.field_id,
                });
            }
            out.add(&record)
        })
        .await
    }
}
