//! Lines in the log about changes that open or close an account.
//!
//! Whoever finds an open browser can set a new password without the old one, because the API has
//! no field for it. So an administrator must be able to see when that was, and
//! from where. The lines never have a password, a token or a mail address.

use crate::Actor;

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
