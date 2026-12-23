use std::collections::{BTreeMap, BTreeSet};

use depaper_database::Connection;
use depaper_database::sea_query::SelectStatement;

use crate::{Error, Kind};

/// The positions of objects that can be below each other.
#[derive(Default)]
pub(crate) struct Tree {
    parents: BTreeMap<i64, Option<i64>>,
    children: BTreeMap<i64, Vec<i64>>,
}

impl Tree {
    /// Reads the positions of these rows. An object below a missing one is not
    /// below any other one.
    pub async fn read(
        connection: &mut Connection,
        mut rows: SelectStatement,
        kind: Kind,
    ) -> Result<Self, Error> {
        rows.exprs(["id", "parent_id"].map(|name| kind.column(name)));
        let rows: Vec<(i64, Option<i64>)> = connection.fetch_all(&rows).await?;
        Ok(rows.into_iter().collect())
    }

    pub fn parent(&self, id: i64) -> Option<i64> {
        self.parents.get(&id).copied().flatten()
    }

    /// The objects above, the nearest one first.
    pub fn ancestors(&self, id: i64) -> Vec<i64> {
        let mut ancestors = Vec::new();
        let mut above = self.parent(id);
        while let Some(id) = above.filter(|id| !ancestors.contains(id)) {
            ancestors.push(id);
            above = self.parent(id);
        }
        ancestors
    }

    /// The objects below, each one after its parent.
    pub fn descendants(&self, id: i64) -> Vec<i64> {
        let mut found = vec![id];
        self.add_descendants(&mut found);
        found.split_off(1)
    }

    /// Adds the objects below these ones to the list, unless it has them
    /// already.
    pub fn add_descendants(&self, ids: &mut Vec<i64>) {
        let mut known: BTreeSet<_> = ids.iter().copied().collect();
        let mut next = 0;
        while let Some(id) = ids.get(next) {
            let children = self.children.get(id).into_iter().flatten();
            ids.extend(
                children
                    .filter(|child| known.insert(**child))
                    .collect::<Vec<_>>(),
            );
            next += 1;
        }
    }

    /// The number of levels from the root to this object.
    pub fn level(&self, id: i64) -> usize {
        self.ancestors(id).len() + 1
    }

    /// The number of levels from this object to the lowest one below it.
    pub fn height(&self, id: i64) -> usize {
        let lowest = self.descendants(id).into_iter().map(|id| self.level(id));
        lowest.max().map_or(1, |lowest| lowest - self.level(id) + 1)
    }
}

impl FromIterator<(i64, Option<i64>)> for Tree {
    fn from_iter<T: IntoIterator<Item = (i64, Option<i64>)>>(rows: T) -> Self {
        let mut tree = Self::default();
        for (id, parent) in rows {
            tree.parents.insert(id, parent);
            if let Some(parent) = parent {
                tree.children.entry(parent).or_default().push(id);
            }
        }
        tree
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1 has 2 and 3 below it, and 3 has 4.
    fn tree() -> Tree {
        let rows = [
            (1, None),
            (2, Some(1)),
            (3, Some(1)),
            (4, Some(3)),
            (5, None),
        ];
        rows.into_iter().collect()
    }

    #[test]
    fn a_tree_knows_what_is_above_and_below() {
        let tree = tree();
        assert_eq!(tree.ancestors(4), [3, 1]);
        assert_eq!(tree.descendants(1), [2, 3, 4]);
        assert_eq!((tree.level(4), tree.height(1), tree.height(4)), (3, 3, 1));
        let mut ids = vec![4, 3, 5];
        tree.add_descendants(&mut ids);
        assert_eq!(ids, [4, 3, 5]);
        let mut ids = vec![5, 3];
        tree.add_descendants(&mut ids);
        assert_eq!(ids, [5, 3, 4]);
    }

    #[test]
    fn a_circle_has_an_end() {
        let tree: Tree = [(1, Some(2)), (2, Some(1))].into_iter().collect();
        assert_eq!(tree.descendants(1), [2]);
        assert_eq!(tree.ancestors(1), [2, 1]);
    }
}
