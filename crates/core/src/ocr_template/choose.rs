//! A template selected by a user and templates selected by content have
//! different rules. Read the eligible definitions again before committing.
use std::collections::BTreeMap;

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query};
use depaper_matching::{Answer, Limit, Rules, Stop};
use depaper_texts::Text;

use super::OcrTemplate;
use crate::matching::{rule, search};
use crate::object::{plain, read, visible};
use crate::{Access, Action, Actor, Error, Grants, Imports, Kind, Problems, Right};

pub(crate) enum Target<'a> {
    Stored(i64),
    Incoming(&'a Grants),
}

impl Target<'_> {
    async fn editable(
        &self,
        connection: &mut Connection,
        owner: Option<i64>,
        author: &Actor,
    ) -> Result<bool, Error> {
        if !author.may(Right::To(Action::Change, Kind::Document)) {
            return Ok(false);
        }
        if author.is_superuser() || owner.is_none() || owner == author.user_id() {
            return Ok(true);
        }
        match self {
            Self::Stored(id) => {
                match author
                    .require_all(connection, Access::Change, Kind::Document, &[*id])
                    .await
                {
                    Ok(()) => Ok(true),
                    Err(Error::Forbidden(_) | Error::NotFound) => Ok(false),
                    Err(error) => Err(error),
                }
            }
            Self::Incoming(grants) => {
                let Some(user) = author.user_id() else {
                    return Ok(false);
                };
                let membership = Query::select()
                    .column(Alias::new("group_id"))
                    .from(Alias::new("depaper_user_groups"))
                    .and_where(Expr::col(Alias::new("user_id")).eq(user))
                    .take();
                let groups: Vec<(i64,)> = connection.fetch_all(&membership).await?;
                let granted = |who: &crate::Holders| {
                    who.users.contains(&user) || groups.iter().any(|(id,)| who.groups.contains(id))
                };
                // A change grant also grants view when the document is stored.
                Ok(granted(&grants.change))
            }
        }
    }
}

pub(crate) async fn templates(
    connection: &mut Connection,
    caller: Option<&Actor>,
    target: Target<'_>,
    owner: Option<i64>,
    chosen: Option<i64>,
) -> Result<Vec<OcrTemplate>, Error> {
    let system = Actor::system();
    let reader = caller.unwrap_or(&system);
    let kind = Kind::OcrTemplate;
    let mut rows = visible::<OcrTemplate>(reader);
    if let Some(id) = chosen {
        rows.and_where(kind.column("id").eq(id));
    } else {
        rows.and_where(kind.column("is_enabled").eq(true))
            .and_where(kind.column("match_text").ne(""))
            .and_where(kind.column("match_algorithm").between(1, 5));
        if let Some(user) = owner {
            let Some(viewer) = Actor::of_user(connection, user).await? else {
                return Ok(Vec::new());
            };
            rows.cond_where(viewer.condition(Access::See, kind));
        }
    }
    rows.order_by_expr(kind.column("name_sort"), Order::Asc)
        .order_by_expr(kind.column("id"), Order::Asc);
    let mut allowed = BTreeMap::new();
    let mut found = Vec::new();
    for row in read::<OcrTemplate>(connection, &plain(reader), rows).await? {
        let template = row.object;
        let fits = match template.owner_id {
            _ if chosen.is_some() => true,
            None => owner.is_none(),
            Some(user) => {
                if let Some(answer) = allowed.get(&user) {
                    *answer
                } else {
                    let answer = match Actor::of_user(connection, user).await? {
                        Some(author) => target.editable(connection, owner, &author).await?,
                        None => false,
                    };
                    allowed.insert(user, answer);
                    answer
                }
            }
        };
        if fits {
            found.push(template);
        }
    }
    Ok(found)
}

/// An unknown template and a template outside the user's view give the same answer.
pub(crate) async fn check_choice(
    connection: &mut Connection,
    actor: &Actor,
    choice: Option<i64>,
) -> Result<(), Error> {
    if let Some(id) = choice {
        let kind = Kind::OcrTemplate;
        let query = visible::<OcrTemplate>(actor)
            .expr(kind.column("id"))
            .and_where(kind.column("id").eq(id))
            .take();
        if connection.fetch_optional::<(i64,)>(&query).await?.is_none() {
            return Err(Problems::one(
                "template",
                Text::MissingObject {
                    kind: kind.code(),
                    id,
                },
            )
            .into());
        }
    }
    Ok(())
}

pub(crate) async fn matching(
    imports: &Imports,
    forms: Vec<OcrTemplate>,
    text: String,
    stop: &Stop,
) -> Result<Vec<OcrTemplate>, Error> {
    if forms.is_empty() {
        return Ok(forms);
    }
    let own = imports.own_program().to_owned();
    let limit = Limit::new(imports.settings().expression_time);
    let stop = stop.clone();
    imports
        .with_files(move || {
            let rules = forms
                .iter()
                .map(|form| {
                    let label = &form.label;
                    rule(
                        label.match_algorithm(),
                        &label.match_text,
                        label.match_ignores_case,
                    )
                })
                .collect::<Option<Vec<_>>>()
                .ok_or(Error::OcrRule)?;
            let (answers, error) = search(&Rules::new(rules), &text, &own, limit, &stop);
            if error.is_some() || forms.len() != answers.len() {
                return Err(Error::OcrRule);
            }
            let mut selected = Vec::new();
            for (form, answer) in forms.into_iter().zip(answers) {
                match answer {
                    Answer::Yes(_) => selected.push(form),
                    Answer::No => {}
                    _ => return Err(Error::OcrRule),
                }
            }
            Ok(selected)
        })
        .await
}
