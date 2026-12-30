//! The fetch of mails: the job of the server, and the command that does it by hand.

use anyhow::Context;
use clap::Args;
use depaper_config::Settings;
use depaper_core::{Archive, Imports, Mailroom, Round, TaskKind, counted, escaped, reasons};
use depaper_mail::Mailboxes;
use depaper_tasks::{Failure, Jobs, Outcome, Running, Schedule};
use jiff::Timestamp;

use crate::commands::{Maintenance, Work};
use crate::old_files;

pub fn room(settings: &Settings, imports: &Imports) -> Mailroom {
    let mailboxes = Mailboxes::new(
        settings.mail.certificates.clone(),
        settings.allows_internal_mail_servers,
    );
    let room = Mailroom::new(imports.clone(), mailboxes);
    if settings.decrypt_mail {
        room.with_decryption(settings.gnupg_home.clone())
    } else {
        room
    }
}

/// When the server fetches mails by itself. Nothing else decides it.
pub async fn schedule(settings: &Settings, archive: &Archive) -> anyhow::Result<Schedule> {
    match settings.mail_schedule {
        Some(schedule) => Ok(schedule),
        None => Ok(archive.usual_mail_schedule().await?),
    }
}

/// Does what follows the fetches, as long as the server runs. Without a schedule, it leaves
/// the mails alone that were there at the start, because the database can be a copy.
pub async fn follow_up(
    schedule: &Schedule,
    room: Mailroom,
) -> anyhow::Result<impl Future<Output = ()> + use<>> {
    let after = match schedule {
        Schedule::Disabled => room.newest_mail().await?,
        Schedule::At(_) => 0,
    };
    if after > 0 {
        tracing::info!(
            "PAPERLESS_EMAIL_TASK_CRON is disable, so mails from before this start stay as they \
             are on the mail server until somebody fetches the mails of their account"
        );
    }
    Ok(room.follow_up(after))
}

/// Says how many mailboxes the schedule reads. An installation that is only a copy, for
/// a trial, would take the mails away from the real one. At the first start it is a
/// warning, because nobody can take the first mails back.
pub async fn announce(settings: &Settings, archive: &Archive) -> anyhow::Result<()> {
    let (all, pending) = archive.mail_workflows().await?;
    if all > 0 {
        tracing::warn!(
            "enabled workflows with mail actions: {all}. Of these, {pending} cannot send until a local administrator reviews and saves the actions. For a trial, turn the workflows off or start without PAPERLESS_EMAIL_HOST"
        );
    }
    let Schedule::At(cron) = schedule(settings, archive).await? else {
        return Ok(());
    };
    let zone = &settings.time_zone;
    let now = Timestamp::now().to_zoned_datetime(zone.clone());
    let count = archive.count_mailboxes().await?;
    let Some(next) = cron.next_after(&now).filter(|_| count > 0) else {
        return Ok(());
    };
    let next = next.to_zoned_datetime(zone.clone());
    let words = format!(
        "the server fetches the mails of {}, on {} at the latest, and the mail rules can delete \
         or move mails on the mail server; PAPERLESS_EMAIL_TASK_CRON=disable stops it",
        counted(count, "account"),
        next.strftime("%Y-%m-%d at %H:%M")
    );
    match archive.has_no_mail_run().await? {
        true => tracing::warn!("{words}, for example in a copy that you only try"),
        false => tracing::info!("{words}"),
    }
    Ok(())
}

pub fn with_fetches(jobs: Jobs, schedule: Schedule, room: Mailroom) -> Jobs {
    let has_schedule = schedule != Schedule::Disabled;
    let run = move |task| fetch(room.clone(), task, has_schedule);
    jobs.with(TaskKind::MailFetch, schedule, run)
}

/// Fetches the mails for a task. Without a list of accounts, it takes all.
async fn fetch(room: Mailroom, task: Running, has_schedule: bool) -> Result<Outcome, Failure> {
    let accounts = task.input_value("account_ids");
    let accounts: Option<Vec<i64>> = accounts.and_then(|ids| serde_json::from_value(ids).ok());
    let fetched = tokio::select! {
        fetched = room.fetch_accounts(accounts.as_deref(), has_schedule) => fetched,
        // Every mail is either in the archive completely or not at all.
        () = task.stopped() => return Err(Failure::new("ServerEnded", "The server ended.")),
    };
    match fetched {
        Ok(Some(round)) => Ok(outcome(round)),
        Ok(None) => Ok(Outcome::default().with("message", WORKS_ALREADY)),
        Err(error) => {
            tracing::error!("cannot fetch the mails: {}", reasons(&error));
            let words = "Depaper cannot fetch the mails. Its log has the reason.";
            Err(Failure::new("MailError", words))
        }
    }
}

const WORKS_ALREADY: &str = "Another fetch of mails is running, so this one did nothing.";

fn outcome(round: Round) -> Outcome {
    let mut outcome = Outcome::default()
        .with("account_count", round.accounts)
        .with("mail_count", round.mails)
        .with("file_count", round.files);
    // Everybody can see the tasks of the schedule. The names are only in the log.
    for (name, accounts) in [
        ("failed_accounts", round.failed.len()),
        (
            "accounts_with_more_mails",
            round.open.len() + round.next.len(),
        ),
    ] {
        if accounts > 0 {
            outcome = outcome.with(name, accounts);
        }
    }
    outcome
}

/// Fetch the mails of all accounts. The server can run meanwhile, and it does the
/// imports
#[derive(Args)]
pub struct MailFetcher {}

impl Maintenance for MailFetcher {
    const NAME: &'static str = "mail_fetcher";

    async fn run(self, mut work: Work<'_>) -> anyhow::Result<()> {
        let engines = work.engines.take().context("the checks found an error")?;
        let (archive, settings) = (work.archive.clone(), work.settings);
        let imports = engines.open(archive, settings, old_files(settings)).await?;
        let room = room(settings, &imports);
        let has_schedule = schedule(settings, imports.archive()).await? != Schedule::Disabled;
        let fetch = async { Ok::<_, anyhow::Error>(room.fetch_all(has_schedule).await?) };
        let left = "the next fetch takes the other mails";
        match work.unless_stopped(fetch, left).await? {
            Some(round) => tracing::info!("{}", summary(&round)),
            None => tracing::info!("another fetch of mails is running, so nothing was done"),
        }
        Ok(())
    }
}

fn summary(round: &Round) -> String {
    let next = round.next.iter().map(|(_, name)| name);
    let open: Vec<_> = round.open.iter().chain(next).collect();
    let mut text = format!(
        "{} of {} wait for the import by the server",
        counted(round.files, "file"),
        counted(round.mails, "mail")
    );
    for (words, accounts) in [
        (
            "these accounts have more mails, which the next fetch takes",
            open,
        ),
        (
            "these accounts had a problem, and the lines above have the reasons",
            round.failed.iter().collect(),
        ),
    ] {
        if !accounts.is_empty() {
            let names: Vec<_> = accounts
                .iter()
                .map(|name| escaped(name).to_string())
                .collect();
            text += &format!("; {words}: {}", names.join(", "));
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_summary_names_the_accounts_with_a_problem() {
        let mut round = Round {
            mails: 1,
            files: 2,
            ..Round::default()
        };
        let words = "2 files of 1 mail wait for the import by the server";
        assert_eq!(summary(&round), words);
        round.failed = vec!["Box".into(), "Bank".into()];
        assert!(summary(&round).ends_with("have the reasons: \"Box\", \"Bank\""));
    }
}
