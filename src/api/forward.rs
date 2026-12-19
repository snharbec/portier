//! The setting for forwarding Home mail, and forwarding by hand; the sending itself is `mail::forward`.

use axum::{
    Json,
    extract::{Path, State},
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    auth::CurrentUser,
    error::{ApiError, ApiResult},
    mail::{forward, smtp},
    state::{AppState, now},
    undo::{self, Step},
};

#[derive(Deserialize)]
pub struct Input {
    /// One address; empty turns forwarding off.
    to: String,
}

/// Saves the address. Only mail arriving from now on is forwarded to it, also when it replaces
/// another address.
pub async fn update(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(input): Json<Input>,
) -> ApiResult<Json<Value>> {
    let to = input.to.trim();
    let to = if to.is_empty() {
        String::new()
    } else {
        let list = smtp::parse_recipients(to).map_err(|e| ApiError::bad_request(e.to_string()))?;
        let [mailbox] = list.as_slice() else {
            return Err(ApiError::bad_request("give one address to forward to"));
        };
        mailbox.email.to_string()
    };
    let own: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM accounts WHERE user_id = ? AND lower(address) = lower(?))")
            .bind(user.id)
            .bind(&to)
            .fetch_one(&state.db)
            .await?;
    if own {
        return Err(ApiError::bad_request(
            "this is an address of one of your accounts here: its mail is in Portier already",
        ));
    }
    sqlx::query(
        "UPDATE users SET forward_home_since = CASE WHEN forward_home_to = ? THEN forward_home_since ELSE ? END,
                          forward_home_to = ?
         WHERE id = ?",
    )
    .bind(&to)
    .bind(now())
    .bind(&to)
    .bind(user.id)
    .execute(&state.db)
    .await?;
    state.forward.notify_one();
    Ok(Json(json!({ "forward_home_to": to })))
}

/// Forwards one mail to the saved address, whoever sent it and wherever it is. It goes out once
/// the time to undo has passed.
pub async fn forward_message(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
) -> ApiResult<Json<Value>> {
    let to: String = sqlx::query_scalar("SELECT forward_home_to FROM users WHERE id = ?")
        .bind(user.id)
        .fetch_one(&state.db)
        .await?;
    if to.is_empty() {
        return Err(ApiError::bad_request(
            "choose the address to forward to in Settings, under Forwarding",
        ));
    }
    let (key, before) = forward::claim(&state, user.id, id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    state.notify(user.id, "mail");
    let task = state.clone();
    let user_id = user.id;
    let (address, held_key, held_before) = (to.clone(), key.clone(), before.clone());
    let token = undo::hold(&state, user.id, vec![Step::Forward { key, before }], async move {
        forward::send_by_hand(&task, user_id, id, &address, &held_key, held_before).await
    });
    Ok(Json(json!({ "to": to, "undo": token })))
}

/// Each mail goes out on its own, and mail servers limit how many they take from one sender.
const MAX_FORWARDS: usize = 100;
const MAX_SELECTION: usize = 1000;

#[derive(Deserialize)]
pub struct Selection {
    /// Whole conversations: every mail in them, as the conversation shows them.
    #[serde(default)]
    thread_ids: Vec<i64>,
    #[serde(default)]
    message_ids: Vec<i64>,
}

/// The mails a selection stands for, oldest first, so they arrive in their order. Each mail once,
/// although copies of it may sit in several folders or accounts. With `newest_only` a conversation
/// stands for its newest mail, the one its row in a list shows.
async fn selected(state: &AppState, user_id: i64, selection: &Selection, newest_only: bool) -> ApiResult<Vec<i64>> {
    if selection.thread_ids.len() + selection.message_ids.len() > MAX_SELECTION {
        return Err(ApiError::bad_request("too many mails selected at once"));
    }
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT MIN(m.id) FROM messages m JOIN folders f ON f.id = m.folder_id
         WHERE m.user_id = ?1 AND f.role != 'limbo'
           AND (m.id IN (SELECT value FROM json_each(?3))
                OR (m.thread_id IN (SELECT value FROM json_each(?2))
                    AND (NOT ?4 OR m.id = (SELECT id FROM messages WHERE thread_id = m.thread_id
                                           ORDER BY date DESC, id DESC LIMIT 1))))
         GROUP BY {} ORDER BY MIN(m.date), MIN(m.id)",
        forward::KEY
    )))
    .bind(user_id)
    .bind(serde_json::to_string(&selection.thread_ids).map_err(anyhow::Error::from)?)
    .bind(serde_json::to_string(&selection.message_ids).map_err(anyhow::Error::from)?)
    .bind(newest_only)
    .fetch_all(&state.db)
    .await?)
}

/// How many mails forwarding a selection would send, to be shown before it is done.
pub async fn count_selected(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(selection): Json<Selection>,
) -> ApiResult<Json<Value>> {
    Ok(Json(json!({
        "all": selected(&state, user.id, &selection, false).await?.len(),
        "newest": selected(&state, user.id, &selection, true).await?.len(),
        "limit": MAX_FORWARDS,
    })))
}

#[derive(Deserialize)]
pub struct ForwardSelected {
    #[serde(flatten)]
    selection: Selection,
    to: String,
    #[serde(default)]
    newest_only: bool,
}

/// Forwards the selected mails, each as a mail of its own. They go out once the time to undo
/// has passed. This leaves the marks of the Home forwarding alone: it is about another address.
pub async fn forward_selected(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(input): Json<ForwardSelected>,
) -> ApiResult<Json<Value>> {
    let recipients = smtp::parse_recipients(&input.to).map_err(|e| ApiError::bad_request(e.to_string()))?;
    if recipients.is_empty() {
        return Err(ApiError::bad_request("say whom to forward the mails to"));
    }
    let to = recipients
        .iter()
        .map(|m| m.email.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let ids = selected(&state, user.id, &input.selection, input.newest_only).await?;
    if ids.is_empty() {
        return Err(ApiError::not_found());
    }
    if ids.len() > MAX_FORWARDS {
        return Err(ApiError::bad_request(format!(
            "these are {} mails; at most {MAX_FORWARDS} can be forwarded at once",
            ids.len()
        )));
    }
    let mails = ids.len();
    let (task, user_id, address) = (state.clone(), user.id, to.clone());
    // Nothing is put back to undo this: until the time is up, nothing has happened.
    let token = undo::hold(&state, user.id, vec![], async move {
        if let Err(e) = forward::enqueue(&task, user_id, &ids, &address).await {
            tracing::error!(user_id, "selected mail not forwarded: {e:#}");
            task.notify(user_id, "forward_failed");
        }
    });
    Ok(Json(json!({ "to": to, "mails": mails, "undo": token })))
}
