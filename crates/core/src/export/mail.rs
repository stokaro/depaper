//! Mail accounts and mail rules.

use depaper_database::FromRow;

use super::Records;
use super::record::{Record, fields, optional_time};
use crate::{Error, mail_account};

#[derive(FromRow)]
struct Account {
    id: i64,
    name: String,
    imap_server: String,
    imap_port: Option<i32>,
    imap_security: i32,
    username: String,
    password: String,
    is_token: bool,
    refresh_token: Option<String>,
    token_expires_at: Option<i64>,
    character_set: String,
    account_type: i32,
    owner_id: Option<i64>,
}

#[derive(FromRow)]
struct Rule {
    id: i64,
    account_id: i64,
    name: String,
    position: i32,
    is_enabled: bool,
    folder: String,
    filter_from: Option<String>,
    filter_to: Option<String>,
    filter_subject: Option<String>,
    filter_body: Option<String>,
    filter_attachment_filename_include: Option<String>,
    filter_attachment_filename_exclude: Option<String>,
    maximum_age_days: i32,
    attachment_type: i32,
    consumption_scope: i32,
    pdf_layout: i32,
    action: i32,
    action_parameter: Option<String>,
    assign_title_from: i32,
    assign_correspondent_from: i32,
    assign_correspondent_id: Option<i64>,
    assign_document_type_id: Option<i64>,
    assign_owner_from_rule: bool,
    stop_processing: bool,
    owner_id: Option<i64>,
}

impl Records<'_> {
    pub(super) async fn mail(&mut self) -> Result<(), Error> {
        let sql = "SELECT * FROM depaper_mail_accounts ORDER BY id";
        self.each(sql, |out, account: Account| {
            let id = account.id;
            let server = (
                &*account.imap_server,
                account.imap_port,
                account.imap_security,
            );
            let place = |column| mail_account::place(id, column, server);
            let owner = format!("the mail account {id}");
            let password = out.secret(
                &account.password,
                &place("password"),
                &format!("the password of {owner}"),
            );
            let token = account.refresh_token.as_deref().map(|token| {
                let what = format!("the refresh token of {owner}");
                out.secret(token, &place("refresh_token"), &what)
            });
            let fields = fields! {
                "owner": account.owner_id,
                "name": account.name,
                "imap_server": account.imap_server.as_str(),
                "imap_port": account.imap_port,
                "imap_security": account.imap_security,
                "username": account.username,
                "password": password,
                "is_token": account.is_token,
                "character_set": account.character_set,
                "account_type": account.account_type,
                "refresh_token": token.flatten(),
                "expiration": optional_time(account.token_expires_at),
            };
            out.add(&Record::new("paperless_mail.mailaccount", id, fields))
        })
        .await?;
        let sql = "SELECT rule_id, tag_id FROM depaper_mail_rule_tags ORDER BY rule_id, tag_id";
        let mut tags = self.lists::<i64>(sql).await?;
        let sql = "SELECT * FROM depaper_mail_rules ORDER BY id";
        self.each(sql, |out, rule: Rule| {
            let fields = fields! {
                "owner": rule.owner_id,
                "name": rule.name,
                "order": rule.position,
                "account": rule.account_id,
                "enabled": rule.is_enabled,
                "folder": rule.folder,
                "filter_from": rule.filter_from,
                "filter_to": rule.filter_to,
                "filter_subject": rule.filter_subject,
                "filter_body": rule.filter_body,
                "filter_attachment_filename_include": rule.filter_attachment_filename_include,
                "filter_attachment_filename_exclude": rule.filter_attachment_filename_exclude,
                "maximum_age": rule.maximum_age_days,
                "attachment_type": rule.attachment_type,
                "consumption_scope": rule.consumption_scope,
                "pdf_layout": rule.pdf_layout,
                "action": rule.action,
                "action_parameter": rule.action_parameter,
                "assign_title_from": rule.assign_title_from,
                "assign_document_type": rule.assign_document_type_id,
                "assign_correspondent_from": rule.assign_correspondent_from,
                "assign_correspondent": rule.assign_correspondent_id,
                "assign_owner_from_rule": rule.assign_owner_from_rule,
                "stop_processing": rule.stop_processing,
                "assign_tags": tags.remove(&rule.id).unwrap_or_default(),
            };
            out.add(&Record::new("paperless_mail.mailrule", rule.id, fields))
        })
        .await
    }
}
