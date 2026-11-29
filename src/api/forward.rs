//! The setting for forwarding Home mail; the forwarding itself is `mail::forward`.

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
