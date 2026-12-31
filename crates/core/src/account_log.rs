//! Lines in the log about changes that open or close an account.
//!
//! Whoever finds an open browser can set a new password without the old one, because the API has
//! no field for it. So an administrator must be able to see when that was, and
//! from where. The lines never have a password, a token or a mail address.

use crate::Actor;

/// Only changes that the owner should hear about. Never carry the new
/// credentials, or the new address, in a notice.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum AccountChange {
    Password,
    Address,
    Token,
    SecondFactorOff,
}

pub struct AccountNotice {
    user: i64,
    pub email: String,
    pub change: AccountChange,
    pub at: jiff::Timestamp,
}

struct Notices {
    reserve: Box<dyn Fn(i64, AccountChange) -> bool + Send + Sync>,
    pending: std::cell::RefCell<Vec<AccountNotice>>,
}

tokio::task_local! {
    static NOTICES: Notices;
}

impl AccountChange {
    /// Call after commit, with the address from the transaction. Looking it
    /// up later could send the message to a different person.
    pub(crate) fn record(self, user: i64, email: &str) {
        if !email.is_empty() {
            let _ = NOTICES.try_with(|notices| {
                // Reserve now. A later change may finish its HTTP response first.
                if (notices.reserve)(user, self) {
                    notices.pending.borrow_mut().push(AccountNotice {
                        user,
                        email: email.to_owned(),
                        change: self,
                        at: jiff::Timestamp::now(),
                    });
                }
            });
        }
    }
}

impl AccountNotice {
    /// Keep a request's changes together, including changes by an administrator.
    /// Commands and servers without mail collect nothing.
    pub async fn collect<F: Future>(
        work: F,
        reserve: impl Fn(i64, AccountChange) -> bool + Send + Sync + 'static,
    ) -> (F::Output, Vec<Self>) {
        let notices = Notices {
            reserve: Box::new(reserve),
            pending: Default::default(),
        };
        NOTICES
            .scope(notices, async {
                let result = work.await;
                (result, NOTICES.with(|notices| notices.pending.take()))
            })
            .await
    }

    pub(crate) fn enabled() -> bool {
        NOTICES.try_with(|_| ()).is_ok()
    }

    pub async fn language(&self, archive: &crate::Archive) -> Result<Option<String>, crate::Error> {
        let mut connection = archive.database().connection().await?;
        let settings = crate::preferences::stored(&mut connection, self.user, None).await?;
        Ok(settings
            .get("language")
            .and_then(|code| code.as_str())
            .map(str::to_owned))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[tokio::test]
    async fn the_first_change_reserves_the_notice_even_if_its_response_is_last() {
        let taken = Arc::new(AtomicBool::new(false));
        let slot = || {
            let taken = Arc::clone(&taken);
            move |user, change: AccountChange| {
                assert_eq!(user, 7);
                assert!(change == AccountChange::Address);
                !taken.swap(true, Ordering::SeqCst)
            }
        };
        let first = async {
            AccountChange::Address.record(7, "first@example.test");
            let later = async { AccountChange::Address.record(7, "second@example.test") };
            let (_, notices) = AccountNotice::collect(later, slot()).await;
            assert!(notices.is_empty());
        };
        let (_, notices) = AccountNotice::collect(first, slot()).await;
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].email, "first@example.test");
    }
}

/// What has changed.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Did {
    SetPassword,
    ChangeAddress,
    CreateToken,
    AddLink,
    RemoveLink,
    TurnOffSecondFactor,
}

/// Call this after the change is written. Commands and the server itself write lines of their own.
pub(crate) fn tell(actor: &Actor, account: &str, did: Did) {
    let Some(who) = actor.name() else { return };
    let words = match did {
        Did::SetPassword => "set a new password",
        Did::ChangeAddress => "changed the mail address",
        Did::CreateToken => "created a new API token",
        Did::AddLink => "linked an identity provider",
        Did::RemoveLink => "removed a link to an identity provider",
        Did::TurnOffSecondFactor => "turned off the second factor",
    };
    let whose = match account == who {
        true => String::new(),
        false => format!(" for {}", quoted(account)),
    };
    let from = match actor.address() {
        Some(address) => format!("from {address}"),
        None => "from an unknown address".into(),
    };
    let who = quoted(who);
    tracing::info!(target: "paperless.auth", "{who} has {words}{whose}, {from}");
}

/// Backticks are only for failed sign-ins. A filter that blocks what it finds between two of them
/// must not find an address here, and a name can look like one.
fn quoted(name: &str) -> String {
    format!("\"{}\"", name_in_log(name).replace('"', "_"))
}

/// The name of a user for a line in the log. It cannot look like the end of the name, or like
/// another line.
pub fn name_in_log(name: &str) -> String {
    let signs = name.chars().take(150).map(|character| match character {
        '`' | '\u{2028}' | '\u{2029}' => '_',
        character if character.is_control() => '_',
        character => character,
    });
    signs.collect()
}
