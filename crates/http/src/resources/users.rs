use depaper_core::{NewPassword, Order, User, UserInput};
use schemars::JsonSchema;
use serde::Serialize;

use crate::api::{Call, EditableResource, Failure, Fields, Filters, Resource};

/// Every answer has this text in place of the password.
pub(super) const HIDDEN_PASSWORD: &str = "**********";

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "User")]
pub(crate) struct UserJson {
    id: i64,
    username: String,
    email: String,
    /// Always the same text. A client can send it back without an effect.
    password: &'static str,
    first_name: String,
    last_name: String,
    #[schemars(extend("format" = "date-time"))]
    date_joined: String,
    is_staff: bool,
    is_active: bool,
    is_superuser: bool,
    /// IDs of groups
    groups: Vec<i64>,
    /// Codes such as `view_document`, without the ones of the groups
    user_permissions: Vec<String>,
    /// Codes such as `documents.view_document` from the groups. A superuser has
    /// all of them.
    inherited_permissions: Vec<String>,
    is_mfa_enabled: bool,
}

impl Resource for User {
    const PATHS: [&'static str; 2] = ["users/", "users/{id}/"];
    type Json = UserJson;
    const ORDERS: &'static [(&'static str, Order<Self>)] = &[("username", Self::BY_NAME)];
    const DEFAULT_ORDER: &'static [Order<Self>] = &[Self::BY_NAME];

    fn json(self, call: &Call) -> Result<UserJson, Failure> {
        Ok(UserJson {
            id: self.id,
            username: self.username,
            email: self.email,
            password: HIDDEN_PASSWORD,
            first_name: self.first_name,
            last_name: self.last_name,
            date_joined: call.local_time(self.joined_at),
            is_staff: self.is_staff,
            is_active: self.is_active,
            is_superuser: self.is_superuser,
            groups: self.groups,
            user_permissions: self.permissions,
            inherited_permissions: self.inherited_permissions,
            is_mfa_enabled: self.has_second_factor,
        })
    }

    fn filters(filters: &mut Filters<'_, Self>) {
        let names = [
            "username__istartswith",
            "username__iendswith",
            "username__icontains",
            "username__iexact",
        ];
        filters.name(names, Self::with_name);
    }
}

impl EditableResource for User {
    fn input(fields: &mut Fields<'_>) -> UserInput {
        UserInput {
            username: fields.field("username").required().text(150),
            has_any_name: false,
            email: fields.field("email").email_or_empty(),
            password: new_password(fields),
            first_name: fields.field("first_name").text_or_empty(150),
            last_name: fields.field("last_name").text_or_empty(150),
            joined_at: fields.field("date_joined").time(),
            is_staff: fields.field("is_staff").boolean(),
            is_active: fields.field("is_active").boolean(),
            is_superuser: fields.field("is_superuser").boolean(),
            groups: fields.field("groups").ids(),
            permissions: fields.field("user_permissions").texts(),
        }
    }
}

/// Clients send back what they got, so asterisks are no new password.
pub(super) fn new_password(fields: &mut Fields<'_>) -> Option<NewPassword> {
    let password = fields.field("password").secret();
    let password = password.filter(|text| text.chars().any(|character| character != '*'));
    password.map(NewPassword::new)
}
