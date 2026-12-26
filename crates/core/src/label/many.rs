//! One change of many tags, correspondents, document types or storage paths. It
//! changes all of them, or none if there is a problem with one.

use std::collections::{BTreeMap, BTreeSet};

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_texts::Text;

use super::Label;
use crate::object::{
    self, LOCKS_AT_ONCE, existing, filtered, ids, lock_all, lock_rows, repeated, visible,
};
use crate::tree::Tree;
use crate::{
    Access, Action, Actor, Archive, Editable, Error, Filter, Kind, Object, Problems, Right,
    SharingInput, SharingWay, sharing,
};

/// The labels for one operation.
#[derive(Clone)]
pub enum LabelSelection<T> {
    /// Exactly these ones. A missing one is an error, and one that the actor
    /// cannot see is the same error.
    Ids(Vec<i64>),
    /// Everything that the actor can see and that passes the filters, except
    /// what the actor may never delete or change.
    Matching(Vec<Filter<T>>),
}

/// What an operation has done.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ManyChanged {
    /// In a deletion, these are also the tags below the selected ones.
    pub ids: Vec<i64>,
    /// The ones that the actor cannot see anymore, because somebody else owns
    /// them now. A deletion has none.
    pub hidden: Vec<i64>,
}

impl Archive {
    /// Deletes the selected labels, and all tags below selected ones. The
    /// documents stay. The rules are the ones for a single label.
    ///
    /// `expected` has everything that may go, for a caller who has asked a
    /// person before. If another label would go too, for example a tag that came
    /// below a selected one meanwhile, nothing changes, and the result is
    /// [`Error::MoreThanExpected`].
    pub async fn delete_labels<T: Editable>(
        &self,
        actor: &Actor,
        selection: &LabelSelection<T>,
        expected: Option<&[i64]>,
    ) -> Result<ManyChanged, Error> {
        const {
            // The deletion of a storage path moves files, see #98.
            let kind = T::KIND;
            assert!(matches!(
                kind,
                Kind::Tag | Kind::Correspondent | Kind::DocumentType
            ));
        }
        self.require_for_labels(actor, Action::Delete, selection)
            .await?;
        let changed = repeated(|| self.try_to_delete_labels(actor, selection, expected)).await?;
        self.ring();
        self.follow_names_later();
        Ok(changed)
    }

    async fn try_to_delete_labels<T: Editable>(
        &self,
        actor: &Actor,
        selection: &LabelSelection<T>,
        expected: Option<&[i64]>,
    ) -> Result<ManyChanged, Error> {
        let mut transaction = self.database().begin().await?;
        // A request that is refused must not hold the documents of others. It
        // would also take longer than one for labels that do not exist, and so
        // tell that there is a hidden one.
        let selected = match selection {
            LabelSelection::Ids(ids) => {
                check::<T>(&mut transaction, actor, ids).await?;
                ids.clone()
            }
            LabelSelection::Matching(filters) => {
                matching::<T>(&mut transaction, actor, Access::Delete, filters).await?
            }
        };
        let (all, _) = to_delete::<T>(&mut transaction, actor, &selected, expected).await?;
        super::hold_documents(&mut transaction, T::KIND, &all).await?;
        let selected = hold(&mut transaction, actor, Access::Delete, selection).await?;
        let (all, levels) = to_delete::<T>(&mut transaction, actor, &selected, expected).await?;
        let labels = super::read(&mut transaction, T::KIND, &all).await?;
        let labels: Vec<&Label> = labels.iter().collect();
        let mut change = self.change(&mut transaction, actor);
        super::before_deletion(&mut change, T::KIND, &labels).await?;
        let place = T::KIND.place();
        sharing::remove_all(&mut transaction, place.grants().unwrap_or_default(), &all).await?;
        // The lowest ones first, because a tag cannot lose its parent.
        for level in levels.values().rev() {
            for ids in level.chunks(LOCKS_AT_ONCE) {
                let delete = Query::delete()
                    .from_table(Alias::new(place.table))
                    .and_where(Expr::col(Alias::new("id")).is_in(ids.iter().copied()))
                    .take();
                transaction.execute(&delete).await?;
            }
        }
        transaction.commit().await?;
        Ok(ManyChanged {
            ids: all,
            hidden: Vec::new(),
        })
    }

    /// Changes the owner and the grants of the selected labels. With filters,
    /// the tags below the found ones change too.
    pub async fn share_labels<T: Object>(
        &self,
        actor: &Actor,
        selection: &LabelSelection<T>,
        input: &SharingInput,
        way: SharingWay,
    ) -> Result<ManyChanged, Error> {
        const {
            let kind = T::KIND;
            assert!(matches!(
                kind,
                Kind::Tag | Kind::Correspondent | Kind::DocumentType | Kind::StoragePath
            ));
        }
        self.require_for_labels(actor, Action::Change, selection)
            .await?;
        repeated(|| self.try_to_share_labels(actor, selection, input, way)).await
    }

    async fn try_to_share_labels<T: Object>(
        &self,
        actor: &Actor,
        selection: &LabelSelection<T>,
        input: &SharingInput,
        way: SharingWay,
    ) -> Result<ManyChanged, Error> {
        let mut transaction = self.database().begin().await?;
        let selected = hold(&mut transaction, actor, Access::Change, selection).await?;
        let all = match selection {
            LabelSelection::Matching(_) => {
                with_descendants::<T>(&mut transaction, &selected).await?.0
            }
            LabelSelection::Ids(_) => selected.clone(),
        };
        require_each::<T>(&mut transaction, actor, Access::Share, &selected, &all).await?;
        sharing::check(&mut transaction, input, ["owner", GENERAL])
            .await?
            .into_result(())?;
        let owner = match (way, input.owner) {
            // Nobody takes an owner away while adding rights.
            (SharingWay::Add, Some(None)) => None,
            (_, owner) => owner,
        };
        if let Some(owner) = owner {
            for ids in all.chunks(LOCKS_AT_ONCE) {
                let mut update = Query::update()
                    .table(Alias::new(T::KIND.place().table))
                    .value(Alias::new("owner_id"), owner)
                    .and_where(Expr::col(Alias::new("id")).is_in(ids.iter().copied()))
                    .take();
                if way == SharingWay::Add {
                    update.and_where(Expr::col(Alias::new("owner_id")).is_null());
                }
                transaction.execute(&update).await.map_err(taken)?;
            }
        }
        if let Some(grants) = &input.grants {
            sharing::write_all(&mut transaction, T::KIND, &all, grants, way).await?;
        }
        let mut seen = BTreeSet::new();
        for part in all.chunks(LOCKS_AT_ONCE) {
            let of_part = T::KIND.column("id").is_in(part.iter().copied());
            let rows = visible::<T>(actor).and_where(of_part).take();
            seen.extend(ids::<T>(&mut transaction, rows).await?);
        }
        let hidden = all.iter().filter(|id| !seen.contains(id)).copied();
        let hidden = hidden.collect();
        transaction.commit().await?;
        Ok(ManyChanged { ids: all, hidden })
    }

    /// The right for the kind. Whoever can see the labels hears first that one
    /// of the IDs is wrong, as in v3.6.3. Nobody else learns which IDs exist.
    async fn require_for_labels<T: Object>(
        &self,
        actor: &Actor,
        action: Action,
        selection: &LabelSelection<T>,
    ) -> Result<(), Error> {
        let right = Right::To(action, T::KIND);
        if let LabelSelection::Ids(ids) = selection
            && !actor.may(right)
            && actor.may(Right::To(Action::View, T::KIND))
        {
            let mut connection = self.database().connection().await?;
            check::<T>(&mut connection, actor, ids).await?;
        }
        actor.require(right)
    }
}

/// The field for a problem that belongs to the whole request.
const GENERAL: &str = "non_field_errors";

fn taken(error: depaper_database::Error) -> Error {
    match error.is_unique_violation() {
        true => Problems::one("error", Text::NamesTaken).into(),
        false => error.into(),
    }
}

/// The IDs must be different, and the actor must see each of the labels.
async fn check<T: Object>(
    connection: &mut Connection,
    actor: &Actor,
    ids: &[i64],
) -> Result<(), Error> {
    if ids.is_empty() {
        return Err(Problems::one(GENERAL, Text::ObjectsOrAll).into());
    }
    let different: BTreeSet<_> = ids.iter().copied().collect();
    let of_these = connection.system().id_in_set(T::KIND.column("id"), ids);
    let rows = visible::<T>(actor).and_where(of_these).take();
    let found = object::ids::<T>(connection, rows).await?.len();
    match different.len() == ids.len() && found == ids.len() {
        true => Ok(()),
        false => Err(Problems::one(GENERAL, Text::ObjectsNotUnique).into()),
    }
}

/// Finds the selected labels, and keeps everybody from changing them until the
/// end of the transaction. The IDs are in order.
async fn hold<T: Object>(
    connection: &mut Connection,
    actor: &Actor,
    access: Access,
    selection: &LabelSelection<T>,
) -> Result<Vec<i64>, Error> {
    let mut held = match selection {
        LabelSelection::Ids(ids) => ids.clone(),
        LabelSelection::Matching(_) if T::IS_TREE => Vec::new(),
        LabelSelection::Matching(filters) => {
            matching::<T>(connection, actor, access, filters).await?
        }
    };
    if T::IS_TREE {
        lock_all::<T>(connection).await?;
    } else {
        let rows = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new(T::KIND.place().table))
            .take();
        lock_rows::<(i64,)>(connection, &rows, &held).await?;
    }
    // Another change can have been faster than the lock.
    match selection {
        LabelSelection::Ids(ids) => check::<T>(connection, actor, ids).await?,
        LabelSelection::Matching(filters) => {
            let found = matching::<T>(connection, actor, access, filters).await?;
            match T::IS_TREE {
                true => held = found,
                false => held.retain(|id| found.binary_search(id).is_ok()),
            }
        }
    }
    held.sort_unstable();
    Ok(held)
}

/// What the filters find and the actor may use in this way, in the order of the
/// IDs.
async fn matching<T: Object>(
    connection: &mut Connection,
    actor: &Actor,
    access: Access,
    filters: &[Filter<T>],
) -> Result<Vec<i64>, Error> {
    let mut rows = filtered(connection, actor, filters).await?;
    rows.cond_where(actor.condition(access, T::KIND));
    let mut found = object::ids::<T>(connection, rows).await?;
    found.sort_unstable();
    Ok(found)
}

/// The labels by their level in the tree. Without a tree, there is one level.
type Levels = BTreeMap<usize, Vec<i64>>;

/// Everything that a deletion of these labels takes, if the actor may do it and
/// nothing else than expected goes away.
async fn to_delete<T: Object>(
    connection: &mut Connection,
    actor: &Actor,
    selected: &[i64],
    expected: Option<&[i64]>,
) -> Result<(Vec<i64>, Levels), Error> {
    let (all, levels) = with_descendants::<T>(connection, selected).await?;
    require_each::<T>(connection, actor, Access::Delete, selected, &all).await?;
    if let Some(expected) = expected {
        let expected: BTreeSet<_> = expected.iter().collect();
        if !all.iter().all(|id| expected.contains(id)) {
            return Err(Error::MoreThanExpected);
        }
    }
    Ok((all, levels))
}

/// The labels and everything below them.
async fn with_descendants<T: Object>(
    connection: &mut Connection,
    selected: &[i64],
) -> Result<(Vec<i64>, Levels), Error> {
    let mut all = selected.to_vec();
    if !T::IS_TREE {
        return Ok((all.clone(), BTreeMap::from([(1, all)])));
    }
    let tree = Tree::read(connection, existing::<T>(), T::KIND).await?;
    tree.add_descendants(&mut all);
    let mut levels = Levels::new();
    for id in &all {
        levels.entry(tree.level(*id)).or_default().push(*id);
    }
    Ok((all, levels))
}

/// Checks a right for the selected labels, and for the ones below them. Those
/// can be hidden, and they refuse the change all the same.
async fn require_each<T: Object>(
    connection: &mut Connection,
    actor: &Actor,
    access: Access,
    selected: &[i64],
    all: &[i64],
) -> Result<(), Error> {
    let selected: BTreeSet<_> = selected.iter().collect();
    let mut is_below = false;
    for part in all.chunks(LOCKS_AT_ONCE) {
        let mut rows = existing::<T>();
        rows.and_where(T::KIND.column("id").is_in(part.iter().copied()))
            .cond_where(actor.condition(access, T::KIND).not());
        for id in ids::<T>(connection, rows).await? {
            if selected.contains(&id) {
                return Err(Error::Forbidden(Text::ObjectsNotAllowed));
            }
            is_below = true;
        }
    }
    match is_below {
        false => Ok(()),
        true => Err(Error::Forbidden(Text::LowerTagsOfOthers)),
    }
}
