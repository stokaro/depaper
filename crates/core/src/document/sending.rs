//! Documents that leave the archive in a mail.

use std::collections::BTreeSet;

use depaper_texts::Text;
use serde_json::json;

use super::StoredVersion;
use crate::access::unknown;
use crate::history::{NOTHING, UPDATE, record};
use crate::object::repeated;
use crate::{Action, Actor, Archive, Error, Kind, Problems, Right};

impl Archive {
    /// The newest version of each document, in the order of the list. If the actor cannot
    /// see one of them, or if there is no such document, the result has none.
    pub async fn versions_to_send(
        &self,
        actor: &Actor,
        documents: &[i64],
    ) -> Result<Vec<StoredVersion>, Error> {
        let kind = Kind::Document;
        actor.require(Right::To(Action::View, kind))?;
        let all: BTreeSet<_> = documents.iter().copied().collect();
        let mut connection = self.database().connection().await?;
        // The trash is not a part of this for anybody.
        let system = Actor::system();
        let missing = system.unknown(&mut connection, kind, all.clone());
        if let Some(id) = missing.await?.first() {
            return Err(Problems::one("documents", unknown(kind, *id)).into());
        }
        if !actor.unknown(&mut connection, kind, all).await?.is_empty() {
            return Err(Error::Forbidden(Text::DocumentHidden));
        }
        drop(connection);
        let mut versions = Vec::new();
        for id in documents {
            versions.push(self.stored_version(actor, *id, None).await?);
        }
        Ok(versions)
    }

    /// Notes in the history of these documents who has got them. The mail is out already,
    /// so nothing can stop it anymore.
    pub async fn record_mail(
        &self,
        actor: &Actor,
        versions: &[StoredVersion],
        addresses: &[String],
    ) -> Result<(), Error> {
        let changes = json!({ "Email Sent": [NOTHING, addresses.join(", ")] });
        repeated(async || {
            let mut transaction = self.database().begin().await?;
            let mut change = self.change(&mut transaction, actor);
            for version in versions {
                // The user sent the document. Its history stays visible across versions.
                let document = version.document_id;
                record(&mut change, UPDATE, document, document, &changes).await?;
            }
            transaction.commit().await?;
            Ok(())
        })
        .await
    }
}
