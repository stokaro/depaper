use std::collections::HashSet;

use super::{Copy, row};
use crate::Error;
use crate::old::{MailAccount, MailRule, MailRuleTag, ProcessedMail};

const NAME_LENGTH: usize = 256;

const ACCOUNT_NUMBERS: &str =
    "numbers of mail accounts that do not fit, which are the nearest possible ones now";
const RULE_NUMBERS: &str =
    "numbers of mail rules that do not fit, which are the nearest possible ones now";

/// The takeover has no key to encrypt a secret, so the next start of the server
/// does it. This beginning says that the rest is clear text, also for a password
/// that itself begins like an encrypted one. `secret.rs` in the crate
/// `depaper-core` reads it.
fn in_clear(secret: &str) -> String {
    format!("clear:{secret}")
}

impl Copy<'_, '_> {
    /// The names of the mail rules that the first superuser has. A name is
    /// unique for each owner.
    async fn names_of_the_superuser(&mut self) -> Result<HashSet<String>, Error> {
        let Some(user) = self.known.superuser else {
            return Ok(HashSet::new());
        };
        let sql = format!("SELECT name FROM paperless_mail_mailrule WHERE owner_id = {user}");
        let names: Vec<(String,)> = self.old.all(sql).await?;
        Ok(names.into_iter().map(|(name,)| name).collect())
    }

    pub async fn mail(&mut self) -> Result<(), Error> {
        self.each("ORDER BY id", |known, portion, account: MailAccount| {
            known.add("mail_account", account.id);
            portion.add(
                "depaper_mail_accounts",
                row! {
                    id: account.id,
                    name: account.name,
                    imap_server: account.imap_server,
                    imap_port: known.in_32_bits(account.imap_port, ACCOUNT_NUMBERS),
                    imap_security: account.imap_security,
                    username: account.username,
                    password: in_clear(&account.password),
                    is_token: account.is_token,
                    refresh_token: account.refresh_token.as_deref().map(in_clear),
                    token_expires_at: account.expiration,
                    character_set: account.character_set,
                    account_type: account.account_type,
                    owner_id: known.owner_or_superuser(account.owner_id),
                },
            );
            Ok(())
        })
        .await?;
        let mut names = self.names_of_the_superuser().await?;
        self.each("ORDER BY id", |known, portion, rule: MailRule| {
            if !known.has("mail_account", rule.account_id) {
                known.leave_out("mail rules without a mail account");
                return Ok(());
            }
            let owner_id = known.owner_or_superuser(rule.owner_id);
            let mut name = rule.name;
            if owner_id != rule.owner_id && !names.insert(name.clone()) {
                name = free_name(&name, rule.id, &names);
                names.insert(name.clone());
                known.change("mail rules whose name the superuser had, which have a number now");
            }
            known.add("mail_rule", rule.id);
            portion.add(
                "depaper_mail_rules",
                row! {
                    id: rule.id,
                    account_id: rule.account_id,
                    name: name,
                    position: known.in_32_bits(rule.order, RULE_NUMBERS),
                    is_enabled: rule.enabled,
                    folder: rule.folder,
                    filter_from: rule.filter_from,
                    filter_to: rule.filter_to,
                    filter_subject: rule.filter_subject,
                    filter_body: rule.filter_body,
                    filter_attachment_filename_include: rule.filter_attachment_filename_include,
                    filter_attachment_filename_exclude: rule.filter_attachment_filename_exclude,
                    maximum_age_days: known.in_32_bits(rule.maximum_age, RULE_NUMBERS),
                    attachment_type: rule.attachment_type,
                    consumption_scope: rule.consumption_scope,
                    pdf_layout: rule.pdf_layout,
                    action: rule.action,
                    action_parameter: rule.action_parameter,
                    assign_title_from: rule.assign_title_from,
                    assign_correspondent_from: rule.assign_correspondent_from,
                    assign_correspondent_id:
                        known.reference("correspondent", rule.assign_correspondent_id),
                    assign_document_type_id:
                        known.reference("document_type", rule.assign_document_type_id),
                    assign_owner_from_rule: rule.assign_owner_from_rule,
                    stop_processing: rule.stop_processing,
                    owner_id: owner_id,
                },
            );
            Ok(())
        })
        .await?;
        self.each("ORDER BY id", |known, portion, link: MailRuleTag| {
            if known.has("mail_rule", link.rule_id) && known.has("tag", link.tag_id) {
                portion.add(
                    "depaper_mail_rule_tags",
                    row! { rule_id: link.rule_id, tag_id: link.tag_id, },
                );
            } else {
                known.leave_out("tags of mail rules, where the rule or the tag does not exist");
            }
            Ok(())
        })
        .await?;
        self.each("ORDER BY id", |known, portion, mail: ProcessedMail| {
            if !known.has("mail_rule", mail.rule_id) {
                known.leave_out("records of mails without a mail rule");
                return Ok(());
            }
            portion.add(
                "depaper_processed_mails",
                row! {
                    id: mail.id,
                    rule_id: mail.rule_id,
                    folder: mail.folder,
                    uid: mail.uid,
                    uid_validity: mail.uid_validity,
                    subject: mail.subject,
                    received_at: mail.received,
                    processed_at: mail.processed,
                    status: mail.status,
                    error: mail.error,
                    owner_id: known.owner_or_superuser(mail.owner_id),
                },
            );
            Ok(())
        })
        .await
    }
}

/// A name with the number of the rule, and with a second number if the
/// superuser has a rule with this name too.
fn free_name(name: &str, id: i64, taken: &HashSet<String>) -> String {
    let mut end = format!(" ({id})");
    let mut again = 1;
    loop {
        let start: String = name.chars().take(NAME_LENGTH - end.len()).collect();
        let name = start + &end;
        if !taken.contains(&name) {
            return name;
        }
        again += 1;
        end = format!(" ({id}-{again})");
    }
}
