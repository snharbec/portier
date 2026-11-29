//! Forwarding of Home mail: each mail that arrives in Home is passed on, once, to an address the
//! user chose.
//!
//! The forward is a mail of its own, sent from the account that received the original, with
//! the original quoted and its attachments attached; answers go to the original sender. The
//! original itself is not resent under its sender's name: mail servers rightly refuse mail
//! that claims a sender whose domain did not send it.

use std::time::Duration;

use anyhow::{Result, anyhow};
use lettre::message::Mailbox;

use crate::{
    api::compose::{attachments_of, load_source, quoted_html, with_prefix},
    mail::{
        smtp::{self, Outgoing, SmtpParams},
        sync,
    },
    state::{AppState, now},
};

/// Mail older than this is not forwarded, even from a sender let into Home only now: a forward
/// is for what is new.
const FRESH_SECONDS: i64 = 7 * 24 * 3600;
const BATCH: i64 = 20;

/// What a forward is remembered by: the Message-ID, or the row for mail without one.
const KEY: &str = "CASE WHEN m.message_id != '' THEN m.message_id ELSE 'row:' || m.id END";

#[derive(sqlx::FromRow)]
struct Due {
    id: i64,
    user_id: i64,
    account_id: i64,
    key: String,
    forward_to: String,
}

/// Received mail in Home that arrived since forwarding was turned on and has not been
/// forwarded yet, oldest first, so it arrives in its order. Mail from the user's own addresses
/// and from the address forwarded to is left out: forwarding to another account kept here would
/// otherwise send the same mail round and round.
async fn due(state: &AppState) -> Result<Vec<Due>> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT m.id, m.user_id, m.account_id, {KEY} AS key, u.forward_home_to AS forward_to
         FROM messages m
         JOIN users u ON u.id = m.user_id AND u.forward_home_to != ''
         JOIN folders f ON f.id = m.folder_id AND f.role IN ('inbox', 'archive', 'delayed')
         JOIN threads t ON t.id = m.thread_id
         LEFT JOIN senders s ON s.id = t.sender_id
         WHERE m.is_outgoing = 0 AND m.date >= u.forward_home_since AND m.date >= ?
           AND (t.sender_id IS NULL OR s.category = 'important')
           AND lower(m.from_addr) != lower(u.forward_home_to)
           AND NOT EXISTS (SELECT 1 FROM accounts a
                           WHERE a.user_id = m.user_id AND lower(a.address) = lower(m.from_addr))
           AND NOT EXISTS (SELECT 1 FROM home_forwards h
                           WHERE h.user_id = m.user_id AND h.message_key = {KEY})
         ORDER BY m.date, m.id LIMIT ?"
    )))
    .bind(now() - FRESH_SECONDS)
    .bind(BATCH)
    .fetch_all(&state.db)
    .await?)
}

/// The mail server could not be reached or asked to try later: no reason to give up on the mail.
#[derive(Debug)]
struct TryLater(String);

impl std::fmt::Display for TryLater {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for TryLater {}

/// Forwards one mail. The mark that it was forwarded is written before it goes out: a process
/// that dies while sending leaves the mark behind, so a mail is never forwarded twice.
async fn forward(state: &AppState, mail: &Due) -> Result<()> {
    let claimed = sqlx::query("INSERT OR IGNORE INTO home_forwards (user_id, message_key, at) VALUES (?, ?, ?)")
        .bind(mail.user_id)
        .bind(&mail.key)
        .bind(now())
        .execute(&state.db)
        .await?;
    if claimed.rows_affected() == 0 {
        return Ok(()); // the same mail, received by another account, went out already
    }
    let result = send(state, mail.user_id, mail.id, &mail.forward_to).await;
    match &result {
        Ok(()) => {}
        Err(e) if e.is::<TryLater>() => {
            sqlx::query("DELETE FROM home_forwards WHERE user_id = ? AND message_key = ?")
                .bind(mail.user_id)
                .bind(&mail.key)
                .execute(&state.db)
                .await?;
        }
        Err(e) => {
            // Refused for good: say why once instead of trying forever.
            tracing::warn!(user_id = mail.user_id, message = mail.id, "not forwarded: {e:#}");
            sqlx::query("UPDATE home_forwards SET error = ? WHERE user_id = ? AND message_key = ?")
                .bind(format!("{e:#}"))
                .bind(mail.user_id)
                .bind(&mail.key)
                .execute(&state.db)
                .await?;
        }
    }
    result
}

/// Sends the forward of one mail to `to`. A `TryLater` error means the mail server could not
/// be reached or asked to come back; any other error is a refusal for good.
async fn send(state: &AppState, user_id: i64, message_id: i64, to: &str) -> Result<()> {
    let source = load_source(state, user_id, message_id)
        .await
        .map_err(|e| anyhow!("{}", e.1))?
        .ok_or_else(|| anyhow!("the mail is gone"))?;
    let account = sync::load_account(state, source.account_id)
        .await?
        .ok_or_else(|| anyhow!("the account is gone"))?;
    let from = Mailbox::new(
        Some(account.display_name.clone()).filter(|n| !n.is_empty()),
        account
            .address
            .parse()
            .map_err(|_| anyhow!("the account address is invalid"))?,
    );
    let reply_to = source
        .from_addr
        .parse()
        .ok()
        .map(|address| Mailbox::new(Some(source.from_name.clone()).filter(|n| !n.is_empty()), address));
    let message = smtp::build(Outgoing {
        from,
        to: smtp::parse_recipients(to)?,
        cc: vec![],
        bcc: vec![],
        reply_to,
        subject: with_prefix("Fwd:", &source.subject),
        html: quoted_html("forward", &source),
        in_reply_to: None,
        references: vec![],
        attachments: attachments_of(state, &source).await,
    })?;
    let smtp = SmtpParams::for_account(&account, &state.config.master_key)?;
    smtp.send(message).await.map_err(|e| {
        let permanent = e
            .downcast_ref::<lettre::transport::smtp::Error>()
            .is_some_and(|e| e.is_permanent());
        if permanent {
            e
        } else {
            TryLater(format!("{e:#}")).into()
        }
    })
}

/// How a mail stood before it was forwarded by hand: (when, why it failed) of an earlier
/// forward, if there was one. Undoing the hand forward puts this back.
pub type Before = Option<(i64, Option<String>)>;

/// Marks one mail of `user_id` as forwarded and returns its key and how it stood before. The
/// mark keeps the automatic forward from sending it as well while the hand forward waits.
pub async fn claim(state: &AppState, user_id: i64, message_id: i64) -> Result<Option<(String, Before)>> {
    let key: Option<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT {KEY} FROM messages m WHERE m.id = ? AND m.user_id = ?"
    )))
    .bind(message_id)
    .bind(user_id)
    .fetch_optional(&state.db)
    .await?;
    let Some(key) = key else { return Ok(None) };
    let before: Before = sqlx::query_as("SELECT at, error FROM home_forwards WHERE user_id = ? AND message_key = ?")
        .bind(user_id)
        .bind(&key)
        .fetch_optional(&state.db)
        .await?;
    sqlx::query(
        "INSERT INTO home_forwards (user_id, message_key, at) VALUES (?, ?, ?)
         ON CONFLICT (user_id, message_key) DO UPDATE SET at = excluded.at, error = NULL",
    )
    .bind(user_id)
    .bind(&key)
    .bind(now())
    .execute(&state.db)
    .await?;
    Ok(Some((key, before)))
}

/// Puts a mail's forward mark back as it was before `claim`.
pub async fn unclaim(state: &AppState, user_id: i64, key: &str, before: Before) -> Result<()> {
    match before {
        None => {
            sqlx::query("DELETE FROM home_forwards WHERE user_id = ? AND message_key = ?")
                .bind(user_id)
                .bind(key)
                .execute(&state.db)
                .await?;
        }
        Some((at, error)) => {
            sqlx::query("UPDATE home_forwards SET at = ?, error = ? WHERE user_id = ? AND message_key = ?")
                .bind(at)
                .bind(error)
                .bind(user_id)
                .bind(key)
                .execute(&state.db)
                .await?;
        }
    }
    Ok(())
}

/// Sends a forward asked for by hand, once its time to undo has passed. If it does not go out,
/// the mark is taken back and the user is told.
pub async fn send_by_hand(state: &AppState, user_id: i64, message_id: i64, to: &str, key: &str, before: Before) {
    if let Err(e) = send(state, user_id, message_id, to).await {
        tracing::warn!(user_id, message = message_id, "forward not sent: {e:#}");
        if let Err(e) = unclaim(state, user_id, key, before).await {
            tracing::error!(user_id, message = message_id, "forward mark not taken back: {e:#}");
        }
        state.notify(user_id, "forward_failed");
        return;
    }
    state.notify(user_id, "mail");
}

/// Works through the mail that is due whenever new mail arrives or a sender is let into Home,
/// and once a minute besides.
pub async fn run(state: AppState) {
    loop {
        let wait = match round(&state).await {
            Ok(()) => Duration::from_secs(60),
            Err(e) => {
                tracing::warn!("forwarding: {e:#}");
                Duration::from_secs(300)
            }
        };
        tokio::select! {
            _ = state.forward.notified() => {}
            _ = tokio::time::sleep(wait) => {}
        }
    }
}

pub async fn round(state: &AppState) -> Result<()> {
    // An account whose mail server is not there is tried again later, with all its mail; the
    // other accounts carry on.
    let mut later: Vec<i64> = Vec::new();
    let mut first_error = None;
    for mail in due(state).await? {
        if later.contains(&mail.account_id) {
            continue;
        }
        if let Err(e) = forward(state, &mail).await
            && e.is::<TryLater>()
        {
            later.push(mail.account_id);
            first_error.get_or_insert(e);
        }
    }
    first_error.map_or(Ok(()), Err)
}
