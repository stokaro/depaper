//! Which tags a document has after a change.

use std::collections::BTreeSet;

use crate::tree::Tree;

/// What a client says about the tags of documents.
#[derive(Clone, Copy)]
pub(super) enum TagInput<'a> {
    /// A complete new list, and tags to get rid of.
    List(Option<&'a [i64]>, &'a [i64]),
    /// The tags to remove, and the ones to add then. A tag takes all below it
    /// along, also ones that the actor cannot see.
    Named(&'a [i64], &'a [i64]),
}

/// The same with the tags above and below the named ones. They are the same for
/// all documents, and there can be many of them.
pub(super) enum TagRule<'a> {
    List(Option<&'a [i64]>, &'a [i64]),
    Named(BTreeSet<i64>, BTreeSet<i64>),
}

impl<'a> TagInput<'a> {
    pub fn in_tree(self, tree: &Tree) -> TagRule<'a> {
        match self {
            Self::List(list, unwanted) => TagRule::List(list, unwanted),
            Self::Named(removed, added) => {
                let (removed, added) = named_changes(tree, removed, added);
                TagRule::Named(removed, added)
            }
        }
    }
}

/// Adding a tag restores its ancestors, even after an explicit removal.
/// Use the same sets before queuing the edit and when the task runs.
pub(super) fn named_changes(
    tree: &Tree,
    removed: &[i64],
    added: &[i64],
) -> (BTreeSet<i64>, BTreeSet<i64>) {
    let added = with_ancestors(tree, added.iter());
    let mut removed = removed.to_vec();
    tree.add_descendants(&mut removed);
    let removed = removed
        .into_iter()
        .filter(|id| !added.contains(id))
        .collect();
    (removed, added)
}

impl TagRule<'_> {
    /// The tags that a document has then.
    pub fn after(&self, tags: &Tags<'_>) -> BTreeSet<i64> {
        match self {
            Self::List(list, unwanted) => tags.after(*list, unwanted),
            Self::Named(removed, added) => {
                let kept = tags.current.difference(removed);
                kept.chain(added).copied().collect()
            }
        }
    }
}

fn with_ancestors<'i>(tree: &Tree, tags: impl Iterator<Item = &'i i64>) -> BTreeSet<i64> {
    tags.flat_map(|tag| [vec![*tag], tree.ancestors(*tag)].concat())
        .collect()
}

/// The tags of a document, and what decides about their change.
pub(super) struct Tags<'a> {
    pub tree: &'a Tree,
    pub current: BTreeSet<i64>,
    /// The ones of `current` that the actor cannot see. A client cannot know
    /// that it lost one of them from its list, so a list without them keeps
    /// them.
    pub hidden: BTreeSet<i64>,
}

impl Tags<'_> {
    /// The tags after a client sent a complete new list, and wants to get rid
    /// of some more tags.
    ///
    /// A new tag brings the ones above it. A tag that goes away takes the ones
    /// below it along, also when the list still has them. A hidden tag goes
    /// away only by its ID among the unwanted ones.
    pub fn after(&self, list: Option<&[i64]>, unwanted: &[i64]) -> BTreeSet<i64> {
        let list: BTreeSet<_> = match list {
            Some(list) => list.iter().copied().collect(),
            None => self.current.clone(),
        };
        let added = self.with_ancestors(list.difference(&self.current));
        let mut unwanted: Vec<_> = unwanted
            .iter()
            .copied()
            .filter(|tag| !added.contains(tag))
            .collect();
        self.tree.add_descendants(&mut unwanted);
        let hidden = self.hidden.intersection(&self.current);
        let hidden = self.with_ancestors(hidden.filter(|tag| !unwanted.contains(tag)));
        let missing = self.current.difference(&list).copied();
        let missing = missing.filter(|tag| !added.contains(tag) && !hidden.contains(tag));
        let mut removed: Vec<_> = missing.collect();
        removed.extend(unwanted);
        self.tree.add_descendants(&mut removed);
        let mut tags = self.current.clone();
        tags.retain(|tag| !removed.contains(tag));
        tags.extend(added);
        tags
    }

    fn with_ancestors<'i>(&self, tags: impl Iterator<Item = &'i i64>) -> BTreeSet<i64> {
        with_ancestors(self.tree, tags)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Q is below P, and S below Q. J is below I.
    const P: i64 = 1;
    const Q: i64 = 2;
    const S: i64 = 3;
    const X: i64 = 4;
    const I: i64 = 5;
    const J: i64 = 6;

    fn after(current: &[i64], hidden: &[i64], list: Option<&[i64]>, unwanted: &[i64]) -> Vec<i64> {
        with(current, hidden, TagInput::List(list, unwanted))
    }

    fn with(current: &[i64], hidden: &[i64], input: TagInput<'_>) -> Vec<i64> {
        let parents = [
            (P, None),
            (Q, Some(P)),
            (S, Some(Q)),
            (X, None),
            (I, None),
            (J, Some(I)),
        ];
        let tree = parents.into_iter().collect();
        let tags = Tags {
            tree: &tree,
            current: current.iter().copied().collect(),
            hidden: hidden.iter().copied().collect(),
        };
        input.in_tree(&tree).after(&tags).into_iter().collect()
    }

    #[test]
    fn a_new_list_keeps_the_branches_complete() {
        for (current, list, expected) in [
            (&[][..], &[S][..], &[P, Q, S][..]),
            (&[P, Q, S], &[S, X], &[X]),
            (&[X], &[Q, S, X], &[P, Q, S, X]),
            (&[P, Q, S, X], &[], &[]),
            (&[P, Q, S, X], &[P, Q, S, X], &[P, Q, S, X]),
            (&[P, Q, S], &[P, Q], &[P, Q]),
            // P is above the new Q, so it stays.
            (&[P, X], &[Q], &[P, Q]),
            // An old installation can have a tag without the ones above it.
            (&[S], &[S, X], &[S, X]),
        ] {
            assert_eq!(
                after(current, &[], Some(list), &[]),
                expected,
                "{current:?} {list:?}"
            );
        }
    }

    #[test]
    fn unwanted_tags_go_away_unless_they_are_new() {
        let current = &[I, J, X];
        assert_eq!(after(current, &[], None, &[I]), [X]);
        assert_eq!(after(current, &[], Some(&[I, J, X]), &[I]), [X]);
        assert_eq!(after(&[X], &[], Some(&[J, X]), &[I]), [X, I, J]);
        assert_eq!(after(&[I, X], &[], Some(&[X]), &[I]), [X]);
    }

    #[test]
    fn a_list_keeps_the_tags_that_the_actor_cannot_see() {
        assert_eq!(after(&[P, Q, X], &[Q], Some(&[]), &[]), [P, Q]);
        assert_eq!(after(&[P, Q, X], &[P, Q], Some(&[X]), &[]), [P, Q, X]);
        assert_eq!(after(&[X, I], &[I], Some(&[X]), &[I]), [X]);
    }

    #[test]
    fn named_tags_go_away_with_all_below_them_and_come_with_all_above() {
        for (current, removed, added, expected) in [
            (&[P, Q, S, X][..], &[Q][..], &[][..], &[P, X][..]),
            (&[X], &[], &[S], &[P, Q, S, X]),
            // The removal comes first.
            (&[P, Q, S], &[P], &[Q], &[P, Q]),
            (&[X], &[J], &[X], &[X]),
        ] {
            let named = TagInput::Named(removed, added);
            assert_eq!(with(current, &[], named), expected, "{current:?}");
            assert_eq!(with(current, current, named), expected, "{current:?}");
        }
    }

    #[test]
    fn a_hidden_tag_goes_away_only_by_its_id() {
        // The hidden Q was the only reason for P.
        assert_eq!(after(&[P, Q, X], &[Q], Some(&[X]), &[Q]), [X]);
        assert_eq!(after(&[P, Q, X], &[Q], Some(&[P, X]), &[Q]), [P, X]);
        assert_eq!(after(&[P, Q, X], &[Q], None, &[Q]), [P, X]);
        assert_eq!(after(&[P, Q, S], &[Q, S], Some(&[P]), &[Q]), [P]);
        assert_eq!(after(&[P, Q, S], &[Q, S], Some(&[]), &[S]), [P, Q]);
        assert_eq!(after(&[P, Q, J, I], &[Q, J], Some(&[I]), &[Q]), [I, J]);
    }
}
