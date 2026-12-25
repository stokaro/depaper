//! Gives an app the API token of a user.

use std::collections::BTreeMap;
use std::time::Duration;

use axum::Json;
use depaper_core::{PasswordCheck, go_first, same_account};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::json;

use crate::api::{ApiRequest, Body, Endpoint, Failure, Fields, Input};
use crate::texts::{Text, Texts};
use crate::{authentication, limit};

// Clients compare these two texts, because nothing else tells them to ask for a
// code (#24). They are a part of the contract, and the same in every language.
const MISSING_CODE: &str = "MFA code is required";
const WRONG_CODE: &str = "Invalid MFA code";

#[derive(Serialize, JsonSchema)]
struct Token {
    token: String,
}

struct Credentials {
    username: Option<String>,
    password: Option<String>,
    code: Option<String>,
}

impl Input for Credentials {
    fn name() -> String {
        "Token".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        Self {
            username: fields.field("username").required().text(1000),
            password: fields.field("password").required().secret(),
            code: fields.field("code").text(1000),
        }
    }
}

pub(super) fn endpoint() -> Endpoint<ApiRequest> {
    Endpoint::open("token/").post("create", create)
}

async fn create(request: ApiRequest, body: Body<Credentials>) -> Result<Json<Token>, Failure> {
    let state = &request.state;
    let client = request.visit.client.to_count.map(limit::network);
    // The limit comes first, because the check of a password needs much time.
    // It is for all requests of an address, with a right password too, so a
    // client that leaves does not take its request back.
    state.token_limit.count(client).map_err(too_many)?;
    go_first();
    let input = body.read(&request).await?;
    let (Some(username), Some(password)) = (input.username, input.password) else {
        return Err(Failure::invalid(
            "non_field_errors",
            Text::NameOrPasswordMissing,
        ));
    };
    let check =
        authentication::check_password(state, &username, &password, request.visit.client).await?;
    let actor = match (check, input.code) {
        (PasswordCheck::Right(actor), _) => actor,
        (PasswordCheck::NeedsCode(user), Some(code)) => {
            // Somebody who knows the password could try all codes from many
            // addresses.
            let account = same_account(&username);
            let attempt = state.code_limit.start(account.clone()).map_err(too_many)?;
            let actor =
                authentication::check_code(state, user, &username, &code, request.visit.client)
                    .await?;
            let Some(actor) = actor else {
                attempt.end();
                return Err(needs_code(WRONG_CODE));
            };
            state.code_limit.forget(&account);
            actor
        }
        (PasswordCheck::NeedsCode(_), None) => {
            return Err(needs_code(MISSING_CODE));
        }
        (PasswordCheck::Wrong | PasswordCheck::Inactive | PasswordCheck::Unconfirmed(_), _) => {
            return Err(wrong_password());
        }
    };
    // Without a token, somebody has changed the password in this moment.
    let token = state.archive.token_for(&actor).await?;
    let token = token.ok_or_else(wrong_password)?;
    Ok(Json(Token { token }))
}

fn wrong_password() -> Failure {
    Failure::invalid("non_field_errors", Text::WrongPassword)
}

fn needs_code(text: &str) -> Failure {
    let problems = Texts::Fixed(json!([text]));
    Failure::Invalid(BTreeMap::from([("non_field_errors".into(), problems)]))
}

fn too_many(wait: Duration) -> Failure {
    Failure::TooMany {
        wait: wait.as_secs() + 1,
    }
}
