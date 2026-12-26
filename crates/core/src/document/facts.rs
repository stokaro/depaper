//! The technical details of the stored files of a version.

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query};
use depaper_database::{Connection, FromRow};
use depaper_processing::{Error as ProcessingError, Property, Stop};
use depaper_storage::Folder;

use super::Text;
use super::language::{ENOUGH, language_of};
use super::parts::{one_version, texts};
use super::stored::StoredVersion;
use crate::import::blocking;
use crate::{Actor, Archive, Error, Imports, Kind};

/// What the database knows about the files of a version.
#[derive(Clone, Debug)]
pub struct FileFacts {
    pub stored: StoredVersion,
    /// The name of the file at the upload.
    pub original_name: Option<String>,
    /// Two letters.
    pub language: &'static str,
    pub barcodes: Vec<Barcode>,
}

/// A code that the import has found on a page.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Barcode {
    /// Counted from 1.
    pub page: i32,
    pub value: String,
    /// For example `Code39`.
    pub format: String,
}

/// Ends the work of a request whose client is gone.
pub(crate) struct EndOfRequest(pub Stop);

impl Drop for EndOfRequest {
    fn drop(&mut self) {
        self.0.stop();
    }
}

impl Archive {
    /// The first file or a version of a document that is not in the trash. The
    /// numbers select the file as for [`Archive::stored_version`].
    ///
    /// `usual_language` is a code of Tesseract, for a text that is too short.
    async fn file_facts(
        &self,
        actor: &Actor,
        id: i64,
        version: Option<i64>,
        usual_language: &str,
    ) -> Result<FileFacts, Error> {
        let stored = self.stored_version(actor, id, version).await?;
        let connection = &mut self.database().connection().await?;
        if !is_there(connection, stored.document_id).await? {
            return Err(Error::NotFound);
        }
        let file = one_version(connection, stored.id).await?;
        let file = file.ok_or(Error::NotFound)?;
        let mut text = texts(connection, Text::Beginning(ENOUGH), &[stored.id]).await?;
        let text = text.remove(&stored.id).unwrap_or_default();
        let barcodes = Query::select()
            .columns(["page", "value", "format"].map(Alias::new))
            .from(Alias::new("depaper_document_barcodes"))
            .and_where(Expr::col(Alias::new("file_id")).eq(stored.id))
            .order_by(Alias::new("position"), Order::Asc)
            .take();
        Ok(FileFacts {
            original_name: file.original_name,
            language: language_of(&text, usual_language),
            barcodes: connection.fetch_all(&barcodes).await?,
            stored,
        })
    }
}

async fn is_there(connection: &mut Connection, document: i64) -> Result<bool, Error> {
    let found = Query::select()
        .expr(Kind::Document.column("id"))
        .from(Alias::new(Kind::Document.place().table))
        .and_where(Kind::Document.column("id").eq(document))
        .cond_where(Kind::Document.exists())
        .take();
    let found: Option<(i64,)> = connection.fetch_optional(&found).await?;
    Ok(found.is_some())
}

/// The settings for the text recognition and the programs that read files belong
/// to the imports, so these functions are here and not at the archive.
impl Imports {
    /// The technical details of a version, for whoever can see the document.
    pub async fn file_facts(
        &self,
        actor: &Actor,
        id: i64,
        version: Option<i64>,
    ) -> Result<FileFacts, Error> {
        let settings = self.current_settings().await?;
        let usual = settings.languages.codes().next().unwrap_or_default();
        let archive = self.archive();
        archive.file_facts(actor, id, version, usual).await
    }

    /// The properties inside stored files of one document, each with its folder,
    /// its path and its media type. A stranger has written them, so a child
    /// process with limits reads them, and all of them share one time limit. A
    /// user with more requests waits for their first one.
    pub async fn properties(
        &self,
        actor: &Actor,
        files: &[(Folder, &str, &str)],
    ) -> Result<Vec<Result<Vec<Property>, ProcessingError>>, ProcessingError> {
        if files.is_empty() {
            return Ok(Vec::new());
        }
        let _place = self.place_for_properties(actor).await;
        let files = files.iter();
        let files: Vec<_> = files
            .map(|(folder, path, media_type)| {
                let file = self.media().folder(*folder).join(path);
                (file, (*media_type).to_owned())
            })
            .collect();
        let imports = self.clone();
        let end = EndOfRequest(Stop::new());
        let stop = end.0.clone();
        blocking(move || {
            let zone = &imports.settings().time_zone;
            imports.processing().properties(&files, zone, &stop)
        })
        .await
    }
}
