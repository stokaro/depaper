//! Names that are unique for each owner. In the old database, two objects can have
//! one name all the same: MariaDB has no such rule for objects without an owner, so
//! this happens there when somebody deletes a user.

use std::collections::HashSet;

use super::{Copy, Known};
use crate::Error;

/// The names of one kind of objects, each with its owner.
pub struct Names {
    /// The word for one of them in the log.
    kind: &'static str,
    /// The most characters that the new column takes.
    length: usize,
    old: HashSet<(Option<i64>, String)>,
    given: HashSet<(Option<i64>, String)>,
}

impl Copy<'_, '_> {
    pub async fn names(
        &mut self,
        kind: &'static str,
        table: &str,
        length: usize,
    ) -> Result<Names, Error> {
        let sql =
            format!("SELECT CAST(owner_id AS BIGINT), CAST(name AS TEXT) FROM {table} ORDER BY id");
        Ok(Names {
            kind,
            length,
            old: self.old.all(sql).await?.into_iter().collect(),
            given: HashSet::new(),
        })
    }
}

impl Names {
    /// The name for an object that has the first of these owners in the old
    /// database and the second one from now on. The first object with a name keeps
    /// it, and an object that has it already comes before one that gets its owner.
    /// Another one gets its number behind the name.
    pub fn give(
        &mut self,
        known: &mut Known,
        id: i64,
        [old_owner, owner]: [Option<i64>; 2],
        name: String,
    ) -> String {
        let own = (owner, name);
        let is_free =
            !self.given.contains(&own) && (owner == old_owner || !self.old.contains(&own));
        let (_, name) = own;
        let new = match is_free {
            true => name,
            false => {
                let new = self.with_number(id, owner, &name);
                let kind = self.kind;
                known
                    .renamed
                    .push(format!("{kind} {id} {name:?} is {new:?} now"));
                new
            }
        };
        self.given.insert((owner, new.clone()));
        new
    }

    /// A name with the number of the object, and with a second number if another
    /// one has this name too.
    fn with_number(&self, id: i64, owner: Option<i64>, name: &str) -> String {
        let mut end = format!(" ({id})");
        let mut again = 1;
        loop {
            let start: String = name.chars().take(self.length - end.len()).collect();
            let new = (owner, start + &end);
            if !self.old.contains(&new) && !self.given.contains(&new) {
                return new.1;
            }
            again += 1;
            end = format!(" ({id}-{again})");
        }
    }
}
