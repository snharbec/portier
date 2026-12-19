mod accounts;
mod ai;
mod auth;
pub(crate) mod autoarchive;
mod bulk;
pub(crate) mod compose;
mod files;
mod forward;
mod groups;
mod mail;
mod pictures;
mod portable;
mod saved;
mod templates;

use axum::{
    Router,
    extract::{DefaultBodyLimit, Request, State},
    routing::{delete, get, post, put},
};

use crate::state::AppState;

const MAX_UPLOAD_BYTES: usize = 25 * 1024 * 1024;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/me", get(auth::me))
        .route("/register", post(auth::register))
        .route("/login", post(auth::login))
        .route("/logout", post(auth::logout))
        .route("/password", post(auth::change_password))
        .route("/settings", get(auth::settings).put(auth::update_settings))
        .route("/settings/ai", get(ai::settings).put(ai::update))
        .route("/settings/ai/models", post(ai::models))
        .route("/briefing", get(ai::briefing))
        .route("/settings/auto-archive", put(autoarchive::update))
        .route("/settings/auto-archive/preview", get(autoarchive::preview))
        .route("/settings/forward-home", put(forward::update))
        .route("/users", get(auth::list_users).post(auth::create_user))
        .route("/users/{id}", delete(auth::delete_user))
        .route("/accounts", get(accounts::list).post(accounts::create))
        .route("/accounts/test", post(accounts::test))
        .route("/accounts/{id}", put(accounts::update).delete(accounts::delete))
        .route("/accounts/{id}/folders", get(accounts::folders))
        .route("/mail/actions", post(bulk::apply))
        .route("/mail/forward", post(forward::forward_selected))
        .route("/mail/forward/count", post(forward::count_selected))
        .route("/undo/{token}", post(mail::undo))
        .route("/screener", get(mail::screener))
        .route("/senders", get(mail::senders))
        .route("/senders/{id}/category", post(mail::set_category))
        .route("/senders/{id}/images", post(mail::set_images))
        .route(
            "/senders/{id}/picture",
            post(pictures::upload)
                .delete(pictures::remove)
                .layer(DefaultBodyLimit::max(pictures::MAX_PICTURE_BYTES)),
        )
        .route("/senders/{id}/picture/url", post(pictures::from_url))
        .route("/contacts", get(mail::contacts))
        .route("/export/mail", get(portable::mail))
        .route("/export/settings", get(portable::export_settings))
        .route(
            "/import/settings",
            post(portable::import_settings).layer(DefaultBodyLimit::max(portable::MAX_IMPORT_BYTES)),
        )
        .route(
            "/backup",
            get(portable::backup_settings).put(portable::set_backup_folder),
        )
        .route("/backup/download", get(portable::backup_download))
        .route("/groups", get(groups::list).post(groups::create))
        .route("/groups/{id}", put(groups::update).delete(groups::delete))
        .route("/templates", get(templates::list).post(templates::create))
        .route("/templates/{id}", put(templates::update).delete(templates::delete))
        .route("/avatar", get(mail::avatar))
        .route("/counts", get(mail::counts))
        .route("/threads", get(mail::threads))
        .route("/threads/{id}", get(mail::thread))
        .route("/threads/{id}/summary", get(ai::thread_summary))
        .route("/threads/{id}/seen", post(mail::mark_seen))
        .route("/threads/{id}/note", put(mail::set_note))
        .route("/feed", get(mail::feed))
        .route("/messages/{id}", get(mail::message))
        .route("/messages/{id}/forward-home", post(forward::forward_message))
        .route("/messages/{id}/attachments/{idx}", get(mail::attachment))
        .route("/messages/{id}/cid/{cid}", get(mail::inline_image))
        .route("/attachments", get(files::list))
        .route("/messages/{id}/attachments/{idx}/thumb", get(files::thumb))
        .route("/messages/{id}/attachments/{idx}/view", get(files::view))
        .route("/messages/{id}/attachments/{idx}/pdf", get(files::pdf))
        .route("/search", get(mail::search))
        .route("/searches", get(saved::list).post(saved::create))
        .route("/searches/{id}", put(saved::update).delete(saved::delete))
        .route("/events", get(mail::events))
        .route("/drafts", get(compose::list).post(compose::create))
        .route(
            "/drafts/{id}",
            get(compose::get).put(compose::update).delete(compose::delete),
        )
        .route(
            "/drafts/{id}/attachments",
            post(compose::upload).layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES)),
        )
        .route(
            "/drafts/{id}/attachments/{attachment_id}",
            delete(compose::delete_attachment),
        )
        .route("/drafts/{id}/send", post(compose::send))
}

/// What a request needs the session's request token for: everything that is not a plain read of a
/// cheap view, and the reads that cost the server real work:
///
///   - every changing request (`POST`, `PUT`, `DELETE`);
///   - the downloads that build a file or run a converter: a whole mailbox as mbox, the whole
///     installation as a backup, and an Office document as PDF.
///
/// The page holds the token in its own code, so a request that a mail talks the browser into
/// making, or one from another site, does not carry it. Everything else is left open to the
/// session alone: the page fetches those while the reader works, and they change nothing.
fn needs_token(method: &axum::http::Method, path: &str) -> bool {
    // Signing in, signing up and signing out happen before or without a page that holds a token.
    if matches!(path, "/login" | "/register" | "/logout") {
        return false;
    }
    if !matches!(*method, axum::http::Method::GET | axum::http::Method::HEAD) {
        return true;
    }
    path == "/export/mail" || path == "/backup/download" || path.ends_with("/pdf")
}

/// Refuses a request that does not carry the request token of its session; see [`needs_token`].
pub async fn require_token(
    State(state): State<AppState>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    if !needs_token(request.method(), request.uri().path()) {
        return next.run(request).await;
    }
    let mut parts = Request::new(()).into_parts().0;
    parts.headers = request.headers().clone();
    parts.uri = request.uri().clone();
    if crate::auth::request_allowed(&state, &parts).await {
        next.run(request).await
    } else {
        crate::error::ApiError::forbidden().into_response()
    }
}

#[cfg(test)]
mod tests {
    use axum::{
        Router,
        body::Body,
        http::{Request, StatusCode, header},
    };
    use http_body_util::BodyExt;
    use serde_json::{Value, json};
    use tower::ServiceExt;

    use crate::{config::Config, crypto, state::AppState};

    async fn test_app() -> (TestApp, AppState) {
        test_app_with(false).await
    }

    /// `avatars`: whether sender pictures may be looked up (tests never reach the internet:
    /// they only use what is already in the cache).
    async fn test_app_with(avatars: bool) -> (TestApp, AppState) {
        let data_dir = std::env::temp_dir().join(format!("portier-test-{}", crypto::random_token()));
        std::fs::create_dir_all(&data_dir).unwrap();
        let db = crate::open_database(&format!("sqlite://{}", data_dir.join("test.db").display()))
            .await
            .unwrap();
        let config = Config {
            bind: "127.0.0.1:0".parse().unwrap(),
            data_dir,
            master_key: crypto::random_bytes(),
            open_registration: false,
            sync_max_per_folder: 100,
            soffice: None,
            avatars,
            tls: None,
            cookie_secure: false,
        };
        // Tests run against a mail server on this machine that the test itself names; the check
        // that keeps an account setting off the local network is off for them.
        // SAFETY: set once per test process, read by the sync task; nothing else changes it.
        unsafe { std::env::set_var("PORTIER_MAIL_TEST_SERVER", "1") };
        let state = AppState::new(db, config);
        (TestApp::new(crate::app(state.clone())), state)
    }

    /// Sends a request and returns status, session cookie (if one was set) and JSON body.
    ///
    /// A changing request is the page's own, so it carries the session's request token, which
    /// `TestApp` has asked `/me` for: the rule that a request from a mail frame has no token is
    /// what `requests_from_a_mail_cannot_change_anything` is for.
    async fn call(
        app: &TestApp,
        method: &str,
        path: &str,
        cookie: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Option<String>, Value) {
        let mut request = Request::builder().method(method).uri(path);
        if let Some(cookie) = cookie {
            request = request.header(header::COOKIE, cookie);
            // The page sends its request token with every call, reads included.
            if let Some(token) = app.token_of(cookie).await {
                request = request.header("x-portier-token", token);
            }
        }
        let request = match body {
            Some(json) => request
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json.to_string()))
                .unwrap(),
            None => request.body(Body::empty()).unwrap(),
        };
        let response = app.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let cookie = response
            .headers()
            .get(header::SET_COOKIE)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(';').next())
            .map(str::to_string);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, cookie, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    /// The router under a test, with the request tokens of the sessions it has seen. Asking for a
    /// token is what the page does once it is signed in.
    #[derive(Clone)]
    struct TestApp {
        router: Router,
        tokens: std::sync::Arc<tokio::sync::Mutex<std::collections::HashMap<String, String>>>,
    }

    impl TestApp {
        fn new(router: Router) -> Self {
            Self {
                router,
                tokens: std::sync::Arc::new(tokio::sync::Mutex::new(std::collections::HashMap::new())),
            }
        }

        /// The request token of the session a `Set-Cookie` value carries, asked for once and kept.
        async fn token_of(&self, cookie: &str) -> Option<String> {
            let session = cookie
                .split(';')
                .next()
                .and_then(|pair| pair.trim().split_once('='))
                .map(|(_, value)| value.to_string())?;
            if let Some(token) = self.tokens.lock().await.get(&session) {
                return Some(token.clone());
            }
            let cookie = format!("{}={session}", crate::auth::COOKIE_NAME);
            let me = call_raw(&self.router, "GET", "/api/me", Some(&cookie), None).await.1;
            let token = me["token"].as_str()?.to_string();
            self.tokens.lock().await.insert(session, token.clone());
            Some(token)
        }
    }

    /// Sends one request without a token; used by `TestApp::token_of` and by the test that the
    /// token is required at all.
    async fn call_raw(
        app: &Router,
        method: &str,
        path: &str,
        cookie: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder().method(method).uri(path);
        if let Some(cookie) = cookie {
            request = request.header(header::COOKIE, cookie);
        }
        let request = match body {
            Some(json) => request
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json.to_string()))
                .unwrap(),
            None => request.body(Body::empty()).unwrap(),
        };
        let response = app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    /// Gives `user_id` an account with one inbound message; returns (thread, message, sender).
    async fn seed_mail(state: &AppState, user_id: i64) -> (i64, i64, i64) {
        let db = &state.db;
        let account: i64 = sqlx::query_scalar(
            "INSERT INTO accounts (user_id, label, address, imap_host, imap_port, imap_security, imap_username,
                 smtp_host, smtp_port, smtp_security, smtp_username, password_enc)
             VALUES (?, 'A', 'owner@example.org', 'h', 1, 'none', 'u', 'h', 1, 'none', 'u', 'x') RETURNING id",
        )
        .bind(user_id)
        .fetch_one(db)
        .await
        .unwrap();
        let folder: i64 = sqlx::query_scalar(
            "INSERT INTO folders (account_id, name, role) VALUES (?, 'INBOX', 'inbox') RETURNING id",
        )
        .bind(account)
        .fetch_one(db)
        .await
        .unwrap();
        let sender: i64 =
            sqlx::query_scalar("INSERT INTO senders (user_id, address) VALUES (?, 'anna@example.com') RETURNING id")
                .bind(user_id)
                .fetch_one(db)
                .await
                .unwrap();
        let thread: i64 = sqlx::query_scalar(
            "INSERT INTO threads (user_id, subject, sender_id) VALUES (?, 'Secret', ?) RETURNING id",
        )
        .bind(user_id)
        .bind(sender)
        .fetch_one(db)
        .await
        .unwrap();
        let message: i64 = sqlx::query_scalar(
            "INSERT INTO messages (user_id, account_id, folder_id, uid, thread_id, sender_id, message_id, from_addr,
                 subject, date, body_text)
             VALUES (?, ?, ?, 1, ?, ?, 'm1@example.com', 'anna@example.com', 'Secret', 1, 'confidential words')
             RETURNING id",
        )
        .bind(user_id)
        .bind(account)
        .bind(folder)
        .bind(thread)
        .bind(sender)
        .fetch_one(db)
        .await
        .unwrap();
        (thread, message, sender)
    }

    #[tokio::test]
    async fn first_user_is_admin_and_registration_then_closes() {
        let (app, _state) = test_app().await;
        let creds = json!({ "email": "admin@example.org", "password": "password1" });

        let (status, _, body) = call(&app, "GET", "/api/me", None, None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["setup_needed"], true);

        let (status, cookie, _) = call(&app, "POST", "/api/register", None, Some(creds.clone())).await;
        assert_eq!(status, StatusCode::OK);
        let (_, _, me) = call(&app, "GET", "/api/me", cookie.as_deref(), None).await;
        assert_eq!(me["user"]["is_admin"], true);

        let other = json!({ "email": "eve@example.org", "password": "password2" });
        let (status, _, _) = call(&app, "POST", "/api/register", None, Some(other)).await;
        assert_eq!(status, StatusCode::FORBIDDEN);

        let wrong = json!({ "email": "admin@example.org", "password": "wrong-password" });
        let (status, cookie, _) = call(&app, "POST", "/api/login", None, Some(wrong)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(cookie.is_none());
        let (status, cookie, _) = call(&app, "POST", "/api/login", None, Some(creds)).await;
        assert_eq!(status, StatusCode::OK);
        assert!(cookie.is_some());
    }

    #[tokio::test]
    async fn anonymous_requests_are_rejected() {
        let (app, _state) = test_app().await;
        for path in [
            "/api/accounts",
            "/api/screener",
            "/api/threads?box=important",
            "/api/feed",
            "/api/drafts",
            "/api/users",
        ] {
            let (status, _, _) = call(&app, "GET", path, None, None).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}");
        }
    }

    #[tokio::test]
    async fn users_cannot_see_or_change_each_others_mail() {
        let (app, state) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, admin_cookie, _) = call(&app, "POST", "/api/register", None, Some(admin)).await;
        let admin_cookie = admin_cookie.unwrap();
        let bob = json!({ "email": "bob@example.org", "password": "password2" });
        let (status, _, _) = call(&app, "POST", "/api/users", Some(&admin_cookie), Some(bob.clone())).await;
        assert_eq!(status, StatusCode::OK);
        let (_, bob_cookie, _) = call(&app, "POST", "/api/login", None, Some(bob)).await;
        let bob_cookie = bob_cookie.unwrap();

        let (thread, message, sender) = seed_mail(&state, 1).await;

        // The owner sees the mail.
        let (_, _, screener) = call(&app, "GET", "/api/screener", Some(&admin_cookie), None).await;
        assert_eq!(screener.as_array().unwrap().len(), 1);
        let (status, _, _) = call(
            &app,
            "GET",
            &format!("/api/threads/{thread}"),
            Some(&admin_cookie),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let (_, _, hits) = call(&app, "GET", "/api/search?q=confidential", Some(&admin_cookie), None).await;
        assert_eq!(hits.as_array().unwrap().len(), 1);

        // Bob sees nothing of it.
        for path in [
            "/api/accounts",
            "/api/screener",
            "/api/threads?box=important",
            "/api/feed",
            "/api/senders",
            "/api/search?q=confidential",
        ] {
            let (status, _, body) = call(&app, "GET", path, Some(&bob_cookie), None).await;
            assert_eq!(status, StatusCode::OK, "{path}");
            assert_eq!(body, json!([]), "{path}");
        }
        for path in [
            format!("/api/threads/{thread}"),
            format!("/api/messages/{message}"),
            format!("/api/messages/{message}/attachments/0"),
        ] {
            let (status, _, _) = call(&app, "GET", &path, Some(&bob_cookie), None).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
        }

        // Nor can Bob act on it.
        let junk = json!({ "category": "junk" });
        let (status, _, _) = call(
            &app,
            "POST",
            &format!("/api/senders/{sender}/category"),
            Some(&bob_cookie),
            Some(junk),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let reply = json!({ "kind": "reply", "source_message": message });
        let (status, _, _) = call(&app, "POST", "/api/drafts", Some(&bob_cookie), Some(reply)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (status, _, _) = call(&app, "DELETE", "/api/accounts/1", Some(&bob_cookie), None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _, _) = call(&app, "GET", "/api/users", Some(&bob_cookie), None).await;
        assert_eq!(status, StatusCode::FORBIDDEN);

        // Remembering "show images" is per sender and only for the owner.
        let images = format!("/api/senders/{sender}/images");
        let show = json!({ "show": true });
        let (status, _, _) = call(&app, "POST", &images, Some(&bob_cookie), Some(show.clone())).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let thread_path = format!("/api/threads/{thread}");
        let (_, _, before) = call(&app, "GET", &thread_path, Some(&admin_cookie), None).await;
        assert_eq!(before["messages"][0]["show_images"], false);
        let (status, _, _) = call(&app, "POST", &images, Some(&admin_cookie), Some(show)).await;
        assert_eq!(status, StatusCode::OK);
        let (_, _, after) = call(&app, "GET", &thread_path, Some(&admin_cookie), None).await;
        assert_eq!(after["messages"][0]["show_images"], true);
        let hide = json!({ "show": false });
        call(&app, "POST", &images, Some(&admin_cookie), Some(hide)).await;
        let (_, _, reverted) = call(&app, "GET", &thread_path, Some(&admin_cookie), None).await;
        assert_eq!(reverted["messages"][0]["show_images"], false);

        let category: Option<String> = sqlx::query_scalar("SELECT category FROM senders WHERE id = ?")
            .bind(sender)
            .fetch_one(&state.db)
            .await
            .unwrap();
        assert_eq!(category, None);
    }

    #[tokio::test]
    async fn attachments_page_lists_recent_files_from_accepted_senders_only() {
        use crate::mail::smtp::{self, Outgoing, OutgoingAttachment};

        let (app, state) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, cookie, _) = call(&app, "POST", "/api/register", None, Some(admin)).await;
        let cookie = cookie.unwrap();
        let bob = json!({ "email": "bob@example.org", "password": "password2" });
        call(&app, "POST", "/api/users", Some(&cookie), Some(bob.clone())).await;
        let (_, bob_cookie, _) = call(&app, "POST", "/api/login", None, Some(bob)).await;
        let bob_cookie = bob_cookie.unwrap();

        // seed_mail's message is from 1970: far outside the four weeks.
        let (_, old_message, anna) = seed_mail(&state, 1).await;
        let db = &state.db;
        sqlx::query("UPDATE senders SET category = 'important' WHERE id = ?")
            .bind(anna)
            .execute(db)
            .await
            .unwrap();
        let junk: i64 = sqlx::query_scalar(
            "INSERT INTO senders (user_id, address, category) VALUES (1, 'spam@example.com', 'junk') RETURNING id",
        )
        .fetch_one(db)
        .await
        .unwrap();
        let waiting: i64 =
            sqlx::query_scalar("INSERT INTO senders (user_id, address) VALUES (1, 'new@example.com') RETURNING id")
                .fetch_one(db)
                .await
                .unwrap();

        let mut recent = Vec::new();
        for (n, sender) in [anna, junk, waiting].into_iter().enumerate() {
            let id: i64 = sqlx::query_scalar(
                "INSERT INTO messages (user_id, account_id, folder_id, uid, thread_id, sender_id, message_id,
                     from_addr, subject, date)
                 VALUES (1, 1, 1, ?, 1, ?, ?, 'x@example.com', 'Files', ?) RETURNING id",
            )
            .bind(10 + n as i64)
            .bind(sender)
            .bind(format!("recent{n}@example.com"))
            .bind(crate::state::now() - 3600)
            .fetch_one(db)
            .await
            .unwrap();
            recent.push(id);
        }
        let attach = async |message: i64, idx: i64, name: &str, inline: bool| {
            sqlx::query(
                "INSERT INTO attachments (message_id, idx, filename, mime, size, content_id, inline)
                 VALUES (?, ?, ?, 'image/png', 10, ?, ?)",
            )
            .bind(message)
            .bind(idx)
            .bind(name)
            .bind(inline.then_some("cid1"))
            .bind(inline)
            .execute(db)
            .await
            .unwrap();
        };
        attach(recent[0], 0, "photo.png", false).await;
        attach(recent[0], 1, "inline-logo.png", true).await;
        attach(recent[1], 0, "junk.png", false).await;
        attach(recent[2], 0, "unscreened.png", false).await;
        attach(old_message, 0, "old.png", false).await;

        // A real raw message behind photo.png, so previews can be made from it.
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(900, 300, image::Rgb([10, 120, 200]))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let raw = smtp::build(Outgoing {
            from: "anna@example.com".parse().unwrap(),
            to: smtp::parse_recipients("owner@example.org").unwrap(),
            cc: vec![],
            bcc: vec![],
            reply_to: None,
            subject: "Files".into(),
            html: "<p>see attached</p>".into(),
            in_reply_to: None,
            references: vec![],
            attachments: vec![OutgoingAttachment {
                filename: "photo.png".into(),
                mime: "image/png".into(),
                data: png.into_inner(),
            }],
        })
        .unwrap()
        .formatted();
        let path = state.raw_path(1, recent[0]);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, raw).unwrap();

        let (status, _, body) = call(&app, "GET", "/api/attachments", Some(&cookie), None).await;
        assert_eq!(status, StatusCode::OK);
        let names: Vec<&str> = body["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["filename"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["photo.png"]);
        assert_eq!(body["files"][0]["kind"], "image");
        assert_eq!(body["office_previews"], false);

        let base = format!("/api/messages/{}/attachments/0", recent[0]);
        let (status, _, _) = call(&app, "GET", &format!("{base}/thumb"), Some(&cookie), None).await;
        assert_eq!(status, StatusCode::OK);
        let cached = state.preview_dir(1, recent[0]).join("0.jpg");
        let thumb = image::load_from_memory(&std::fs::read(cached).unwrap()).unwrap();
        assert_eq!((thumb.width(), thumb.height()), (480, 160));
        let (status, _, _) = call(&app, "GET", &format!("{base}/view"), Some(&cookie), None).await;
        assert_eq!(status, StatusCode::OK);
        let (status, _, _) = call(&app, "GET", &format!("{base}/pdf"), Some(&cookie), None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        // Another user gets none of it.
        let (_, _, body) = call(&app, "GET", "/api/attachments", Some(&bob_cookie), None).await;
        assert_eq!(body["files"], json!([]));
        for suffix in ["thumb", "view", "pdf"] {
            let (status, _, _) = call(&app, "GET", &format!("{base}/{suffix}"), Some(&bob_cookie), None).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{suffix}");
        }
    }

    #[tokio::test]
    async fn bulk_actions_change_only_the_users_own_mail() {
        let (app, state) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, cookie, _) = call(&app, "POST", "/api/register", None, Some(admin)).await;
        let cookie = cookie.unwrap();
        let bob = json!({ "email": "bob@example.org", "password": "password2" });
        call(&app, "POST", "/api/users", Some(&cookie), Some(bob.clone())).await;
        let (_, bob_cookie, _) = call(&app, "POST", "/api/login", None, Some(bob)).await;
        let bob_cookie = bob_cookie.unwrap();

        let (thread, message, _) = seed_mail(&state, 1).await;
        let db = &state.db;
        let seen = async || -> bool {
            sqlx::query_scalar("SELECT seen FROM messages WHERE id = ?")
                .bind(message)
                .fetch_one(db)
                .await
                .unwrap()
        };
        let remaining = async || -> i64 {
            sqlx::query_scalar("SELECT COUNT(*) FROM messages")
                .fetch_one(db)
                .await
                .unwrap()
        };
        let act = async |who: &str, body: Value| call(&app, "POST", "/api/mail/actions", Some(who), Some(body)).await;

        // Another user's selection of this mail does nothing.
        let (status, _, body) = act(&bob_cookie, json!({ "action": "read", "thread_ids": [thread] })).await;
        assert_eq!((status, body["affected"].as_i64()), (StatusCode::OK, Some(0)));
        assert!(!seen().await);
        act(&bob_cookie, json!({ "action": "trash", "message_ids": [message] })).await;
        assert_eq!(remaining().await, 1);

        // Read and unread, by conversation and by single mail.
        let (_, _, body) = act(&cookie, json!({ "action": "read", "thread_ids": [thread] })).await;
        assert_eq!(body["affected"], 1);
        assert!(seen().await);
        act(&cookie, json!({ "action": "unread", "message_ids": [message] })).await;
        assert!(!seen().await);

        // No Trash folder known: refuse, and keep the mail.
        let (status, _, body) = act(&cookie, json!({ "action": "trash", "thread_ids": [thread] })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(body["error"].as_str().unwrap().contains("No Trash folder"));
        assert_eq!(remaining().await, 1);

        // Moving needs a folder and the account the mail belongs to.
        let (status, _, _) = act(
            &cookie,
            json!({ "action": "move", "thread_ids": [thread], "account_id": 1 }),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let wrong_account = json!({ "action": "move", "thread_ids": [thread], "account_id": 99, "folder": "Archive" });
        let (status, _, _) = act(&cookie, wrong_account).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (status, _, _) = act(&cookie, json!({ "action": "explode", "thread_ids": [thread] })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(remaining().await, 1);

        // With a Trash folder the mail moves into the mirrored Trash: out of every other list and
        // out of search, into the Trash list. (A mail server that accepts the connection and then
        // says nothing keeps the server-side move pending, so this can be checked without a race.)
        let silent = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        sqlx::query(
            "UPDATE accounts SET trash_folder = 'Trash', imap_host = '127.0.0.1', imap_port = ?, password_enc = ?",
        )
        .bind(silent.local_addr().unwrap().port())
        .bind(crypto::encrypt(&state.config.master_key, "secret").unwrap())
        .execute(db)
        .await
        .unwrap();
        sqlx::query("UPDATE senders SET category = 'important'")
            .execute(db)
            .await
            .unwrap();
        let listed = async |path: &str| -> usize {
            call(&app, "GET", path, Some(&cookie), None)
                .await
                .2
                .as_array()
                .unwrap()
                .len()
        };
        assert_eq!(
            (
                listed("/api/threads?box=important").await,
                listed("/api/threads?box=trash").await
            ),
            (1, 0)
        );
        assert_eq!(listed("/api/search?q=confidential").await, 1);

        let (status, _, body) = act(&cookie, json!({ "action": "trash", "thread_ids": [thread] })).await;
        assert_eq!((status, body["affected"].as_i64()), (StatusCode::OK, Some(1)));
        assert_eq!(remaining().await, 1, "kept locally, in the Trash folder");
        let role: String =
            sqlx::query_scalar("SELECT f.role FROM messages m JOIN folders f ON f.id = m.folder_id WHERE m.id = ?")
                .bind(message)
                .fetch_one(db)
                .await
                .unwrap();
        assert_eq!(role, "trash");
        assert_eq!(
            (
                listed("/api/threads?box=important").await,
                listed("/api/threads?box=trash").await
            ),
            (0, 1)
        );
        assert_eq!(listed("/api/feed?box=trash").await, 1);
        assert_eq!(listed("/api/feed?box=important").await, 0);
        assert_eq!(
            listed("/api/search?q=confidential").await,
            0,
            "the Trash is not searched"
        );
        let (_, _, detail) = call(&app, "GET", &format!("/api/threads/{thread}"), Some(&cookie), None).await;
        assert_eq!(
            (detail["can_trash"].as_bool(), detail["can_archive"].as_bool()),
            (Some(false), Some(false))
        );
        // Trashing what is in the Trash already does nothing.
        let (_, _, body) = act(&cookie, json!({ "action": "trash", "thread_ids": [thread] })).await;
        assert_eq!(body["affected"], 0);

        // While the mail is still on its way to the Trash on the server it cannot be taken out.
        assert_eq!(detail["can_restore"], false);
        let (status, _, _) = act(&cookie, json!({ "action": "untrash", "thread_ids": [thread] })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        // The next sync finds it in the Trash folder; then it can go back to the Inbox list.
        sqlx::query("UPDATE messages SET uid = 77 WHERE id = ?")
            .bind(message)
            .execute(db)
            .await
            .unwrap();
        let (_, _, detail) = call(&app, "GET", &format!("/api/threads/{thread}"), Some(&cookie), None).await;
        assert_eq!(detail["can_restore"], true);
        let (_, _, body) = act(&cookie, json!({ "action": "untrash", "thread_ids": [thread] })).await;
        assert_eq!(body["affected"], 1);
        assert_eq!(
            (
                listed("/api/threads?box=important").await,
                listed("/api/threads?box=trash").await
            ),
            (1, 0)
        );
        let (_, _, detail) = call(&app, "GET", &format!("/api/threads/{thread}"), Some(&cookie), None).await;
        assert_eq!(
            (detail["can_trash"].as_bool(), detail["can_restore"].as_bool()),
            (Some(true), Some(false))
        );
        // Untrashing what is not in the Trash is refused.
        let (status, _, _) = act(&cookie, json!({ "action": "untrash", "thread_ids": [thread] })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn slide_actions_are_stored_per_user() {
        let (app, _state) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, cookie, _) = call(&app, "POST", "/api/register", None, Some(admin)).await;
        let cookie = cookie.unwrap();
        let bob = json!({ "email": "bob@example.org", "password": "password2" });
        call(&app, "POST", "/api/users", Some(&cookie), Some(bob.clone())).await;
        let (_, bob_cookie, _) = call(&app, "POST", "/api/login", None, Some(bob)).await;
        let bob_cookie = bob_cookie.unwrap();

        let (_, _, defaults) = call(&app, "GET", "/api/settings", Some(&cookie), None).await;
        assert_eq!(
            defaults,
            json!({ "swipe_left": ["trash"], "swipe_right": ["read"], "auto_archive_weeks": 0,
                "forward_home_to": "" })
        );

        // Order and repeats in the request do not matter; an empty list turns a direction off.
        let change = json!({ "swipe_left": ["trash", "move", "trash"], "swipe_right": [] });
        let (status, _, saved) = call(&app, "PUT", "/api/settings", Some(&cookie), Some(change)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            (&saved["swipe_left"], &saved["swipe_right"]),
            (&json!(["move", "trash"]), &json!([]))
        );
        let (_, _, again) = call(&app, "GET", "/api/settings", Some(&cookie), None).await;
        assert_eq!(
            (&again["swipe_left"], &again["swipe_right"]),
            (&saved["swipe_left"], &saved["swipe_right"])
        );

        let bad = json!({ "swipe_left": ["explode"], "swipe_right": [] });
        let (status, _, _) = call(&app, "PUT", "/api/settings", Some(&cookie), Some(bad)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);

        let (_, _, bobs) = call(&app, "GET", "/api/settings", Some(&bob_cookie), None).await;
        assert_eq!(bobs, defaults);
        let (status, _, _) = call(&app, "GET", "/api/settings", None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn search_filters_narrow_the_results() {
        let (app, state) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, cookie, _) = call(&app, "POST", "/api/register", None, Some(admin)).await;
        let cookie = cookie.unwrap();
        // One mail: from anna@example.com, subject "Secret", body "confidential words", dated 1970.
        seed_mail(&state, 1).await;

        // (query as typed, URL-encoded by hand, expected hits)
        let cases = [
            ("confidential", "confidential", 1),
            ("from:anna", "from:anna", 1),
            ("from:ANNA@EXAMPLE", "from:ANNA@EXAMPLE", 1),
            ("from:bob", "from:bob", 0),
            ("confidential from:anna", "confidential%20from:anna", 1),
            ("confidential from:bob", "confidential%20from:bob", 0),
            ("subject:secr", "subject:secr", 1),
            ("title:secr", "title:secr", 1),
            ("subject:words", "subject:words", 0),
            ("attachment:false", "attachment:false", 1),
            ("attachment:true", "attachment:true", 0),
            ("received:..1971/01/01", "received:..1971/01/01", 1),
            ("received:01.01.1969..01.01.1971", "received:01.01.1969..01.01.1971", 1),
            ("received:2026/01/01..", "received:2026/01/01..", 0),
            ("received:last month", "received:last%20month", 0),
            ("from:100% (wildcards are literal)", "from:100%25", 0),
            ("from:_nna (wildcards are literal)", "from:_nna", 0),
            // The same filter twice is "either"; different filters are "both".
            ("from:bob from:anna", "from:bob%20from:anna", 1),
            ("from:bob from:carl", "from:bob%20from:carl", 0),
            ("subject:nothing title:secr", "subject:nothing%20title:secr", 1),
            ("from:anna subject:nothing", "from:anna%20subject:nothing", 0),
            (
                "from:bob from:anna subject:nothing subject:secr",
                "from:bob%20from:anna%20subject:nothing%20subject:secr",
                1,
            ),
            (
                "received:2026/01/01.. received:..1971/01/01",
                "received:2026/01/01..%20received:..1971/01/01",
                1,
            ),
            (
                "received:2026/01/01.. received:2025/01/01",
                "received:2026/01/01..%20received:2025/01/01",
                0,
            ),
            (
                "attachment:true attachment:false",
                "attachment:true%20attachment:false",
                1,
            ),
            (
                "confidential from:bob from:anna",
                "confidential%20from:bob%20from:anna",
                1,
            ),
        ];
        for (typed, encoded, expected) in cases {
            let path = format!("/api/search?q={encoded}");
            let (status, _, hits) = call(&app, "GET", &path, Some(&cookie), None).await;
            assert_eq!(status, StatusCode::OK, "{typed}");
            assert_eq!(hits.as_array().unwrap().len(), expected, "{typed}");
        }

        let (status, _, body) = call(&app, "GET", "/api/search?q=received:sometime", Some(&cookie), None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(body["error"].as_str().unwrap().contains("received:sometime"));
    }

    #[tokio::test]
    async fn mail_sent_to_yourself_shows_as_received_mail() {
        let (app, state) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, cookie, _) = call(&app, "POST", "/api/register", None, Some(admin)).await;
        let cookie = cookie.unwrap();
        seed_mail(&state, 1).await;
        let db = &state.db;
        let account = crate::mail::sync::load_account(&state, 1).await.unwrap().unwrap();
        let inbox = crate::mail::store::ensure_folder(db, account.id, "INBOX", "inbox")
            .await
            .unwrap();
        let sent = crate::mail::store::ensure_folder(db, account.id, "Sent", "sent")
            .await
            .unwrap();
        let raw = b"From: Me <owner@example.org>\r\nTo: owner@example.org\r\nSubject: Note to self\r\n\
            Message-ID: <self-1@example.org>\r\nDate: Sat, 3 Oct 2026 10:00:00 +0000\r\n\r\nremember the milk\r\n";

        // The copy kept when sending, then the one the mail server delivers to the inbox.
        crate::mail::store::store_message(&state, &account, &sent, None, true, false, raw)
            .await
            .unwrap();
        let (_, _, home) = call(&app, "GET", "/api/threads?box=important", Some(&cookie), None).await;
        assert_eq!(home.as_array().unwrap().len(), 0, "only sent so far");
        crate::mail::store::store_message(&state, &account, &inbox, Some(9), false, false, raw)
            .await
            .unwrap();

        let (_, _, home) = call(&app, "GET", "/api/threads?box=important", Some(&cookie), None).await;
        let home = home.as_array().unwrap();
        assert_eq!(home.len(), 1, "the mail to yourself is in the Home list");
        assert_eq!(
            (home[0]["subject"].as_str(), home[0]["unread"].as_i64()),
            (Some("Note to self"), Some(1))
        );
        // One conversation with one mail, also listed in Sent; nobody has to screen themselves.
        let (_, _, sent_list) = call(&app, "GET", "/api/threads?box=sent", Some(&cookie), None).await;
        assert_eq!(sent_list[0]["id"], home[0]["id"]);
        let path = format!("/api/threads/{}", home[0]["id"]);
        let (_, _, detail) = call(&app, "GET", &path, Some(&cookie), None).await;
        assert_eq!(detail["messages"].as_array().unwrap().len(), 1);
        let own: Option<String> =
            sqlx::query_scalar("SELECT category FROM senders WHERE address = 'owner@example.org'")
                .fetch_one(db)
                .await
                .unwrap();
        assert_eq!(own.as_deref(), Some("important"));

        // Mail from your own address anywhere else is still your sent mail.
        let archive = crate::mail::store::ensure_folder(db, account.id, "Archive", "archive")
            .await
            .unwrap();
        let other = b"From: owner@example.org\r\nTo: anna@example.com\r\nSubject: Old answer\r\n\
            Message-ID: <old-1@example.org>\r\n\r\nhello\r\n";
        crate::mail::store::store_message(&state, &account, &archive, Some(3), true, false, other)
            .await
            .unwrap();
        let outgoing: bool =
            sqlx::query_scalar("SELECT is_outgoing FROM messages WHERE message_id = 'old-1@example.org'")
                .fetch_one(db)
                .await
                .unwrap();
        assert!(outgoing);
    }

    #[tokio::test]
    async fn every_list_counts_its_unseen_conversations() {
        let (app, state) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, cookie, _) = call(&app, "POST", "/api/register", None, Some(admin)).await;
        let cookie = cookie.unwrap();
        let (thread, message, sender) = seed_mail(&state, 1).await;
        let db = &state.db;
        sqlx::query("UPDATE messages SET seen = 0").execute(db).await.unwrap();
        let unread = async || -> Vec<i64> {
            let (_, _, c) = call(&app, "GET", "/api/counts", Some(&cookie), None).await;
            ["important", "flagged", "feed", "junk", "delayed", "archive", "trash"]
                .iter()
                .map(|list| c[format!("unread_{list}")].as_i64().unwrap())
                .collect()
        };
        let file_under = async |category: &str| {
            sqlx::query("UPDATE senders SET category = ? WHERE id = ?")
                .bind(category)
                .bind(sender)
                .execute(db)
                .await
                .unwrap();
        };
        let move_to = async |role: &str| {
            let folder = crate::mail::store::ensure_folder(db, 1, role, role).await.unwrap();
            sqlx::query("UPDATE messages SET folder_id = ? WHERE id = ?")
                .bind(folder.id)
                .bind(message)
                .execute(db)
                .await
                .unwrap();
        };

        // One unseen conversation is counted in exactly the list that shows it.
        file_under("important").await;
        assert_eq!(unread().await, [1, 0, 0, 0, 0, 0, 0]);
        file_under("feed").await;
        assert_eq!(unread().await, [0, 0, 1, 0, 0, 0, 0]);
        file_under("junk").await;
        assert_eq!(unread().await, [0, 0, 0, 1, 0, 0, 0]);
        file_under("important").await;
        sqlx::query("UPDATE threads SET snoozed_until = unixepoch() + 3600 WHERE id = ?")
            .bind(thread)
            .execute(db)
            .await
            .unwrap();
        assert_eq!(unread().await, [0, 0, 0, 0, 1, 0, 0]);
        sqlx::query("UPDATE threads SET snoozed_until = NULL")
            .execute(db)
            .await
            .unwrap();
        move_to("archive").await;
        assert_eq!(unread().await, [0, 0, 0, 0, 0, 1, 0]);
        move_to("trash").await;
        assert_eq!(unread().await, [0, 0, 0, 0, 0, 0, 1]);
        // Seen mail counts nowhere.
        sqlx::query("UPDATE messages SET seen = 1").execute(db).await.unwrap();
        assert_eq!(unread().await, [0; 7]);
    }

    #[tokio::test]
    async fn notes_are_kept_per_conversation_and_found_by_the_search() {
        let (app, state) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, cookie, _) = call(&app, "POST", "/api/register", None, Some(admin)).await;
        let cookie = cookie.unwrap();
        let (thread, message, sender) = seed_mail(&state, 1).await;
        sqlx::query("UPDATE senders SET category = 'important' WHERE id = ?")
            .bind(sender)
            .execute(&state.db)
            .await
            .unwrap();
        let path = format!("/api/threads/{thread}/note");
        let hits = async |typed: &str| -> Vec<Value> {
            let path = format!("/api/search?q={}", typed.replace(' ', "%20"));
            let (_, _, body) = call(&app, "GET", &path, Some(&cookie), None).await;
            body.as_array().unwrap().clone()
        };

        assert_eq!(hits("receipt").await.len(), 0);
        assert_eq!(hits("note:").await.len(), 0);
        let note = json!({ "note": "  Tax 2026: receipt for the 100% bike  " });
        let (status, _, body) = call(&app, "PUT", &path, Some(&cookie), Some(note)).await;
        assert_eq!(
            (status, body["note"].as_str()),
            (StatusCode::OK, Some("Tax 2026: receipt for the 100% bike"))
        );

        // Shown with the conversation and in its list.
        let (_, _, detail) = call(&app, "GET", &format!("/api/threads/{thread}"), Some(&cookie), None).await;
        assert_eq!(detail["note"], "Tax 2026: receipt for the 100% bike");
        let (_, _, list) = call(&app, "GET", "/api/threads?box=important", Some(&cookie), None).await;
        assert_eq!(list[0]["note"], "Tax 2026: receipt for the 100% bike");

        // Plain words find the note (all of them, any case), and still find mail text.
        for (typed, expected) in [
            ("receipt", 1),
            ("TAX bike", 1),
            ("tax missing", 0),
            ("100%", 1),
            ("10_%", 0),
            ("note:tax", 1),
            ("note:bike note:nothing", 1),
            ("note:nothing", 0),
            ("note:", 1),
            ("note: from:anna", 1),
            ("note: from:carsten", 0),
            ("confidential", 1),
        ] {
            assert_eq!(hits(typed).await.len(), expected, "{typed}");
        }
        let by_note = hits("receipt").await;
        assert_eq!(
            (by_note[0]["id"].as_i64(), by_note[0]["note"].as_str()),
            (Some(message), Some("Tax 2026: receipt for the 100% bike"))
        );
        let by_text = hits("confidential").await;
        assert!(by_text[0]["excerpt"].as_str().unwrap().contains("confidential"));

        // Each hit says which list it is found in.
        assert_eq!(by_text[0]["place"], "home");
        for (change, place) in [
            ("UPDATE senders SET category = 'feed'", "feed"),
            ("UPDATE senders SET category = NULL", "screener"),
            (
                "UPDATE senders SET category = 'important'; UPDATE messages SET flagged = 1",
                "flagged",
            ),
            ("UPDATE threads SET snoozed_until = unixepoch() + 3600", "delayed"),
            (
                "UPDATE threads SET snoozed_until = NULL; UPDATE messages SET flagged = 0, is_outgoing = 1",
                "sent",
            ),
            (
                "UPDATE messages SET is_outgoing = 0; UPDATE folders SET role = 'archive'",
                "archive",
            ),
        ] {
            sqlx::raw_sql(change).execute(&state.db).await.unwrap();
            assert_eq!(hits("confidential").await[0]["place"], place, "{change}");
        }
        sqlx::raw_sql("UPDATE folders SET role = 'inbox'")
            .execute(&state.db)
            .await
            .unwrap();

        // What the Junk list shows is not searched: mail from a junk sender, mail in the Junk
        // folder. Archived mail from a junk sender is in the Archive, and is found there.
        for (change, expected) in [
            ("UPDATE senders SET category = 'junk'", 0),
            ("UPDATE folders SET role = 'archive'", 1),
            (
                "UPDATE senders SET category = 'important'; UPDATE folders SET role = 'junk'",
                0,
            ),
            ("UPDATE folders SET role = 'inbox'", 1),
        ] {
            sqlx::raw_sql(change).execute(&state.db).await.unwrap();
            assert_eq!(hits("confidential").await.len(), expected, "{change}");
            assert_eq!(hits("note:").await.len(), expected, "{change} (found by its note)");
        }

        // Limits: length, and other people's conversations.
        let long = json!({ "note": "x".repeat(2001) });
        let (status, _, _) = call(&app, "PUT", &path, Some(&cookie), Some(long)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let other = json!({ "email": "other@example.org", "password": "password2" });
        call(&app, "POST", "/api/users", Some(&cookie), Some(other.clone())).await;
        let (_, other_cookie, _) = call(&app, "POST", "/api/login", None, Some(other)).await;
        let theirs = json!({ "note": "mine now" });
        let (status, _, _) = call(&app, "PUT", &path, other_cookie.as_deref(), Some(theirs)).await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        // An empty note removes it.
        call(&app, "PUT", &path, Some(&cookie), Some(json!({ "note": " " }))).await;
        assert_eq!(hits("note:").await.len(), 0);
    }

    #[tokio::test]
    async fn a_picture_of_your_own_choosing_replaces_the_looked_up_one() {
        // Lookups are off: only a picture the user chose can be served.
        let (app, state) = test_app_with(false).await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, cookie, _) = call(&app, "POST", "/api/register", None, Some(admin)).await;
        let cookie = cookie.unwrap();
        let (thread, _, sender) = seed_mail(&state, 1).await;
        let picture = format!("/api/senders/{sender}/picture");
        let avatar = "/api/avatar?address=anna@example.com";

        let upload = async |cookie: &str, file: Vec<u8>| -> StatusCode {
            let token = app.token_of(cookie).await.unwrap_or_default();
            let boundary = "----portier-test";
            let mut body = format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.png\"\r\n\
                 Content-Type: image/png\r\n\r\n"
            )
            .into_bytes();
            body.extend(file);
            body.extend(format!("\r\n--{boundary}--\r\n").into_bytes());
            let request = Request::builder()
                .method("POST")
                .uri(&picture)
                .header(header::COOKIE, cookie)
                .header("x-portier-token", token.clone())
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(Body::from(body))
                .unwrap();
            app.router.clone().oneshot(request).await.unwrap().status()
        };
        let served = async || {
            let request = Request::builder()
                .uri(avatar)
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap();
            let response = app.router.clone().oneshot(request).await.unwrap();
            let kind = response
                .headers()
                .get(header::CONTENT_TYPE)
                .map(|v| v.to_str().unwrap().to_string());
            let bytes = response.into_body().collect().await.unwrap().to_bytes();
            (kind, bytes)
        };

        assert_eq!(
            served().await.0.as_deref(),
            Some("application/json"),
            "nothing set yet: not found"
        );

        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(900, 600, image::Rgba([10, 120, 200, 255]))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        assert_eq!(upload(&cookie, png.into_inner()).await, StatusCode::OK);

        // Served as a small JPEG made here, whatever was uploaded.
        let (kind, bytes) = served().await;
        assert_eq!(kind.as_deref(), Some("image/jpeg"));
        let stored = image::load_from_memory(&bytes).unwrap();
        assert!(stored.width() <= 480 && stored.height() <= 480);
        let (_, _, detail) = call(&app, "GET", &format!("/api/threads/{thread}"), Some(&cookie), None).await;
        assert_eq!(detail["sender"]["has_picture"], true);

        // What is not a picture is refused and leaves the old one in place.
        assert_eq!(
            upload(&cookie, b"<svg onload=alert(1)>".to_vec()).await,
            StatusCode::BAD_REQUEST
        );
        assert_eq!(served().await.0.as_deref(), Some("image/jpeg"));
        // Web addresses: https only, and never the local network.
        for url in [
            "http://example.com/a.png",
            "file:///etc/passwd",
            "https://127.0.0.1/a.png",
            "https://localhost/a.png",
        ] {
            let (status, _, _) = call(
                &app,
                "POST",
                &format!("{picture}/url"),
                Some(&cookie),
                Some(json!({ "url": url })),
            )
            .await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{url}");
        }

        // Another user can neither set nor remove it.
        let other = json!({ "email": "other@example.org", "password": "password2" });
        call(&app, "POST", "/api/users", Some(&cookie), Some(other.clone())).await;
        let (_, other_cookie, _) = call(&app, "POST", "/api/login", None, Some(other)).await;
        let other_cookie = other_cookie.unwrap();
        assert_eq!(upload(&other_cookie, vec![1, 2, 3]).await, StatusCode::NOT_FOUND);
        let (status, _, _) = call(&app, "DELETE", &picture, Some(&other_cookie), None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        let (status, _, _) = call(&app, "DELETE", &picture, Some(&cookie), None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            served().await.0.as_deref(),
            Some("application/json"),
            "removed: not found again"
        );
    }

    #[tokio::test]
    async fn actions_can_be_undone_for_a_short_time() {
        let (app, state) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, cookie, _) = call(&app, "POST", "/api/register", None, Some(admin)).await;
        let cookie = cookie.unwrap();
        let (thread, message, sender) = seed_mail(&state, 1).await;
        let db = &state.db;
        // A mail server that accepts the connection and then says nothing: what an action does
        // there stays pending, so only what Portier itself shows is looked at.
        let silent = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        sqlx::query(
            "UPDATE accounts SET archive_folder = 'Archive', trash_folder = 'Trash', imap_host = '127.0.0.1',
                 imap_port = ?, password_enc = ?",
        )
        .bind(silent.local_addr().unwrap().port())
        .bind(crypto::encrypt(&state.config.master_key, "secret").unwrap())
        .execute(db)
        .await
        .unwrap();
        sqlx::query("UPDATE senders SET category = 'important' WHERE id = ?")
            .bind(sender)
            .execute(db)
            .await
            .unwrap();
        sqlx::query("UPDATE messages SET seen = 0").execute(db).await.unwrap();

        // What the lists say about the one conversation: where it is, and whether it is unseen.
        let place = async || -> String {
            for mailbox in ["important", "flagged", "delayed", "archive", "trash"] {
                let path = format!("/api/threads?box={mailbox}");
                let (_, _, list) = call(&app, "GET", &path, Some(&cookie), None).await;
                if let Some(row) = list.as_array().unwrap().first() {
                    return format!("{mailbox} unread={} note={}", row["unread"], row["note"]);
                }
            }
            "nowhere".to_string()
        };
        let act = async |body: Value| -> String {
            let (status, _, answer) = call(&app, "POST", "/api/mail/actions", Some(&cookie), Some(body)).await;
            assert_eq!(status, StatusCode::OK);
            answer["undo"].as_str().expect("an undo token").to_string()
        };
        let undo = async |token: &str| {
            call(&app, "POST", &format!("/api/undo/{token}"), Some(&cookie), None)
                .await
                .0
        };
        let start = "important unread=1 note=\"\"";
        assert_eq!(place().await, start);

        // Every action changes the lists at once and is taken back completely.
        for (action, after) in [
            (
                json!({ "action": "archive", "thread_ids": [thread] }),
                "archive unread=1 note=\"\"",
            ),
            (
                json!({ "action": "trash", "thread_ids": [thread] }),
                "trash unread=1 note=\"\"",
            ),
            (
                json!({ "action": "read", "thread_ids": [thread] }),
                "important unread=0 note=\"\"",
            ),
            (
                json!({ "action": "important", "thread_ids": [thread] }),
                "flagged unread=1 note=\"\"",
            ),
            (
                json!({ "action": "delay", "days": 2, "thread_ids": [thread] }),
                "delayed unread=1 note=\"\"",
            ),
            (
                json!({ "action": "move", "account_id": 1, "folder": "Projects", "thread_ids": [thread] }),
                "nowhere",
            ),
        ] {
            let token = act(action.clone()).await;
            assert_eq!(place().await, after, "{action}");
            assert_eq!(undo(&token).await, StatusCode::OK, "{action}");
            assert_eq!(place().await, start, "after undoing {action}");
            assert_eq!(undo(&token).await, StatusCode::GONE, "a token undoes once");
        }
        // The mail kept its place on the mail server through all of that.
        let uid: Option<i64> = sqlx::query_scalar("SELECT uid FROM messages WHERE id = ?")
            .bind(message)
            .fetch_one(db)
            .await
            .unwrap();
        assert_eq!(uid, Some(1));

        // A note, too.
        let path = format!("/api/threads/{thread}/note");
        let (_, _, saved) = call(&app, "PUT", &path, Some(&cookie), Some(json!({ "note": "keep" }))).await;
        assert_eq!(place().await, "important unread=1 note=\"keep\"");
        assert_eq!(undo(saved["undo"].as_str().unwrap()).await, StatusCode::OK);
        assert_eq!(place().await, start);

        // Somebody else's token is of no use, and after the time is up it is too late.
        let other = json!({ "email": "other@example.org", "password": "password2" });
        call(&app, "POST", "/api/users", Some(&cookie), Some(other.clone())).await;
        let (_, other_cookie, _) = call(&app, "POST", "/api/login", None, Some(other)).await;
        let token = act(json!({ "action": "read", "thread_ids": [thread] })).await;
        let (status, _, _) = call(
            &app,
            "POST",
            &format!("/api/undo/{token}"),
            other_cookie.as_deref(),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::GONE);
        tokio::time::sleep(std::time::Duration::from_millis(600)).await;
        assert_eq!(undo(&token).await, StatusCode::GONE);
        assert_eq!(place().await, "important unread=0 note=\"\"", "it stands");
    }

    #[tokio::test]
    async fn a_mail_goes_out_only_when_sending_can_no_longer_be_undone() {
        let (app, state) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, cookie, _) = call(&app, "POST", "/api/register", None, Some(admin)).await;
        let cookie = cookie.unwrap();
        seed_mail(&state, 1).await;
        // Nothing listens there: an attempt to send fails at once.
        sqlx::query("UPDATE accounts SET smtp_host = '127.0.0.1', smtp_port = 1, password_enc = ?")
            .bind(crypto::encrypt(&state.config.master_key, "secret").unwrap())
            .execute(&state.db)
            .await
            .unwrap();
        let (_, _, created) = call(
            &app,
            "POST",
            "/api/drafts",
            Some(&cookie),
            Some(json!({ "kind": "new" })),
        )
        .await;
        let id = created["id"].as_i64().unwrap();
        let path = format!("/api/drafts/{id}");
        let draft = json!({ "account_id": 1, "to_addrs": "anna@example.com", "cc_addrs": "", "bcc_addrs": "",
            "subject": "Hello", "body_html": "<p>Hi</p>", "forward_attachments": false, "include_quote": false });
        call(&app, "PUT", &path, Some(&cookie), Some(draft.clone())).await;
        let drafts = async || -> usize {
            call(&app, "GET", "/api/drafts", Some(&cookie), None)
                .await
                .2
                .as_array()
                .unwrap()
                .len()
        };
        assert_eq!(drafts().await, 1);

        // Sent: no draft any more, but nothing has gone out yet. Undo makes it a draft again.
        let (status, _, sending) = call(&app, "POST", &format!("{path}/send"), Some(&cookie), None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(drafts().await, 0);
        let (status, _, _) = call(&app, "PUT", &path, Some(&cookie), Some(draft)).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "a mail on its way out is not edited");
        let token = sending["undo"].as_str().unwrap();
        let (status, _, undone) = call(&app, "POST", &format!("/api/undo/{token}"), Some(&cookie), None).await;
        assert_eq!((status, undone["draft"].as_i64()), (StatusCode::OK, Some(id)));
        assert_eq!(drafts().await, 1);
        tokio::time::sleep(std::time::Duration::from_millis(600)).await;
        let (_, _, detail) = call(&app, "GET", &path, Some(&cookie), None).await;
        assert_eq!(detail["draft"]["last_error"], Value::Null, "undone means never tried");

        // Not undone: it is tried, fails here, and comes back as a draft that says why.
        call(&app, "POST", &format!("{path}/send"), Some(&cookie), None).await;
        tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
        assert_eq!(drafts().await, 1);
        let (_, _, detail) = call(&app, "GET", &path, Some(&cookie), None).await;
        assert!(
            detail["draft"]["last_error"]
                .as_str()
                .is_some_and(|reason| !reason.is_empty())
        );
    }

    #[tokio::test]
    async fn long_lists_are_read_in_pages_and_can_be_narrowed_to_unseen_mail() {
        let (app, state) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, cookie, _) = call(&app, "POST", "/api/register", None, Some(admin)).await;
        let cookie = cookie.unwrap();
        let (_, _, sender) = seed_mail(&state, 1).await;
        let db = &state.db;
        let archive = crate::mail::store::ensure_folder(db, 1, "Archive", "archive")
            .await
            .unwrap();
        // 310 archived conversations, all seen but the two oldest.
        for n in 0..310 {
            let thread: i64 =
                sqlx::query_scalar("INSERT INTO threads (user_id, subject, sender_id) VALUES (1, ?, ?) RETURNING id")
                    .bind(format!("Old {n}"))
                    .bind(sender)
                    .fetch_one(db)
                    .await
                    .unwrap();
            sqlx::query(
                "INSERT INTO messages (user_id, account_id, folder_id, uid, thread_id, sender_id, message_id,
                     from_addr, subject, date, seen)
                 VALUES (1, 1, ?, ?, ?, ?, ?, 'anna@example.com', ?, ?, ?)",
            )
            .bind(archive.id)
            .bind(100 + n)
            .bind(thread)
            .bind(sender)
            .bind(format!("old-{n}@example.com"))
            .bind(format!("Old {n}"))
            .bind(1000 + n)
            .bind(n >= 2)
            .execute(db)
            .await
            .unwrap();
        }
        let list = async |query: &str| -> Vec<String> {
            let path = format!("/api/threads?box=archive{query}");
            let (_, _, rows) = call(&app, "GET", &path, Some(&cookie), None).await;
            rows.as_array()
                .unwrap()
                .iter()
                .map(|row| row["subject"].as_str().unwrap().to_string())
                .collect()
        };

        let (_, _, counts) = call(&app, "GET", "/api/counts", Some(&cookie), None).await;
        assert_eq!(counts["unread_archive"], 2);
        // The first page holds the newest 300: the two unseen ones are not on it.
        let first = list("").await;
        assert_eq!(
            (first.len(), first[0].as_str(), first[299].as_str()),
            (300, "Old 309", "Old 10")
        );
        // The next page has the rest, and narrowing to unseen mail finds the two wherever they are.
        assert_eq!(list("&offset=300").await.len(), 10);
        assert_eq!(list("&unseen=1").await, ["Old 1", "Old 0"]);
        assert_eq!(
            list("&limit=5&offset=2").await,
            ["Old 307", "Old 306", "Old 305", "Old 304", "Old 303"]
        );
    }

    /// A stand-in for a mail server: takes every mail it is given and keeps its text.
    async fn fake_smtp() -> (u16, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let mails = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let kept = mails.clone();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let (socket, _) = listener.accept().await.unwrap();
                let kept = kept.clone();
                tokio::spawn(async move {
                    let (read, mut write) = socket.into_split();
                    let mut lines = BufReader::new(read).lines();
                    write.write_all(b"220 fake\r\n").await.unwrap();
                    let mut data: Option<String> = None;
                    while let Ok(Some(line)) = lines.next_line().await {
                        if let Some(text) = data.as_mut() {
                            if line == "." {
                                kept.lock().unwrap().push(data.take().unwrap());
                                write.write_all(b"250 ok\r\n").await.unwrap();
                            } else {
                                text.push_str(&line);
                                text.push('\n');
                            }
                            continue;
                        }
                        let answer: &[u8] = match line.get(..4).unwrap_or("").to_uppercase().as_str() {
                            "EHLO" => b"250-fake\r\n250 AUTH PLAIN LOGIN\r\n",
                            "AUTH" => b"235 ok\r\n",
                            "DATA" => {
                                data = Some(String::new());
                                b"354 go on\r\n"
                            }
                            "QUIT" => b"221 bye\r\n",
                            _ => b"250 ok\r\n",
                        };
                        write.write_all(answer).await.unwrap();
                    }
                });
            }
        });
        (port, mails)
    }

    #[tokio::test]
    async fn home_mail_is_forwarded_once_and_only_from_when_it_is_turned_on() {
        let (app, state) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, cookie, _) = call(&app, "POST", "/api/register", None, Some(admin)).await;
        let cookie = cookie.unwrap();
        let (thread, _, sender) = seed_mail(&state, 1).await;
        let db = &state.db;
        let (port, mails) = fake_smtp().await;
        sqlx::query("UPDATE accounts SET smtp_host = '127.0.0.1', smtp_port = ?, password_enc = ?")
            .bind(port)
            .bind(crypto::encrypt(&state.config.master_key, "secret").unwrap())
            .execute(db)
            .await
            .unwrap();
        let round = async || crate::mail::forward::round(&state).await;
        let set = async |to: &str| {
            call(
                &app,
                "PUT",
                "/api/settings/forward-home",
                Some(&cookie),
                Some(json!({ "to": to })),
            )
            .await
        };

        // Not to an account kept here, and only to one address.
        let (status, _, _) = set("owner@example.org").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (status, _, _) = set("a@example.net, b@example.net").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);

        // Off: nothing goes out, whoever sent it.
        sqlx::query("UPDATE senders SET category = 'important' WHERE id = ?")
            .bind(sender)
            .execute(db)
            .await
            .unwrap();
        sqlx::query("UPDATE messages SET date = unixepoch(), from_name = 'Anna'")
            .execute(db)
            .await
            .unwrap();
        round().await.unwrap();
        assert!(mails.lock().unwrap().is_empty());

        // On: the Home mail goes out once, with answers going to Anna.
        let (status, _, saved) = set(" Me <me@example.net> ").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(saved["forward_home_to"], "me@example.net");
        let (_, _, settings) = call(&app, "GET", "/api/settings", Some(&cookie), None).await;
        assert_eq!(settings["forward_home_to"], "me@example.net");
        // Mail that arrived before forwarding was turned on stays where it is.
        let before = async |key: &str, date: i64, from: &str| {
            sqlx::query(
                "INSERT INTO messages (user_id, account_id, folder_id, uid, thread_id, sender_id, message_id,
                     from_addr, subject, date, body_text)
                 VALUES (1, 1, 1, NULL, ?, ?, ?, ?, 'More', ?, 'more words')",
            )
            .bind(thread)
            .bind(sender)
            .bind(key)
            .bind(from)
            .bind(date)
            .execute(db)
            .await
            .unwrap();
        };
        before("old@example.com", 1, "anna@example.com").await;
        // Mail from yourself or from the address forwarded to would go round and round.
        before("self@example.com", crate::state::now() + 5, "owner@example.org").await;
        before("back@example.com", crate::state::now() + 5, "me@example.net").await;
        sqlx::query("UPDATE messages SET date = unixepoch() + 5 WHERE message_id = 'm1@example.com'")
            .execute(db)
            .await
            .unwrap();
        round().await.unwrap();
        {
            let sent = mails.lock().unwrap();
            assert_eq!(sent.len(), 1, "{sent:?}");
            let mail = &sent[0];
            assert!(mail.contains("Subject: Fwd: Secret"), "{mail}");
            assert!(mail.contains("To: me@example.net"), "{mail}");
            assert!(mail.contains("Reply-To: Anna <anna@example.com>"), "{mail}");
            assert!(mail.contains("From: owner@example.org"), "{mail}");
            assert!(mail.contains("confidential words"), "{mail}");
        }
        round().await.unwrap();
        assert_eq!(mails.lock().unwrap().len(), 1, "forwarded once");

        // The same mail stored again under another row is not forwarded again.
        sqlx::query(
            "INSERT INTO messages (user_id, account_id, folder_id, uid, thread_id, sender_id, message_id,
                 from_addr, subject, date, body_text)
             SELECT user_id, account_id, folder_id, 2, thread_id, sender_id, message_id, from_addr, subject,
                 date, body_text FROM messages WHERE message_id = 'm1@example.com'",
        )
        .execute(db)
        .await
        .unwrap();
        round().await.unwrap();
        assert_eq!(mails.lock().unwrap().len(), 1, "not again");

        // A mail server that cannot be reached is tried again later.
        sqlx::query("UPDATE accounts SET smtp_port = 1")
            .execute(db)
            .await
            .unwrap();
        before("new@example.com", crate::state::now() + 5, "anna@example.com").await;
        assert!(round().await.is_err());
        let marked: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM home_forwards WHERE message_key = 'new@example.com'")
                .fetch_one(db)
                .await
                .unwrap();
        assert_eq!(marked, 0);
        sqlx::query("UPDATE accounts SET smtp_port = ?")
            .bind(port)
            .execute(db)
            .await
            .unwrap();
        round().await.unwrap();
        assert_eq!(mails.lock().unwrap().len(), 2);

        // Off again.
        let (status, _, saved) = set("").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(saved["forward_home_to"], "");
        before("later@example.com", crate::state::now() + 5, "anna@example.com").await;
        round().await.unwrap();
        assert_eq!(mails.lock().unwrap().len(), 2);

        // By hand: any one mail, here one from before forwarding was on. Without an address
        // there is nowhere to send it.
        let old: i64 = sqlx::query_scalar("SELECT id FROM messages WHERE message_id = 'old@example.com'")
            .fetch_one(db)
            .await
            .unwrap();
        let by_hand = format!("/api/messages/{old}/forward-home");
        let (status, _, _) = call(&app, "POST", &by_hand, Some(&cookie), None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        set("me@example.net").await;
        let forwarded = async || -> bool {
            let (_, _, thread) = call(&app, "GET", &format!("/api/threads/{thread}"), Some(&cookie), None).await;
            let messages = thread["messages"].as_array().unwrap().clone();
            let mail = messages.iter().find(|m| m["id"] == old).unwrap();
            mail["forwarded"].as_bool().unwrap()
        };
        assert!(!forwarded().await);

        // Undone in time: nothing goes out, and the mail is not marked.
        let (status, _, answer) = call(&app, "POST", &by_hand, Some(&cookie), None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(answer["to"], "me@example.net");
        assert!(
            forwarded().await,
            "marked at once, so the automatic forward leaves it alone"
        );
        let undo = format!("/api/undo/{}", answer["undo"].as_str().unwrap());
        let (status, _, _) = call(&app, "POST", &undo, Some(&cookie), None).await;
        assert_eq!(status, StatusCode::OK);
        tokio::time::sleep(std::time::Duration::from_millis(600)).await;
        assert_eq!(mails.lock().unwrap().len(), 2);
        assert!(!forwarded().await);

        // Not undone: it goes out once the time is up.
        let (status, _, _) = call(&app, "POST", &by_hand, Some(&cookie), None).await;
        assert_eq!(status, StatusCode::OK);
        tokio::time::sleep(std::time::Duration::from_millis(600)).await;
        {
            let sent = mails.lock().unwrap();
            assert_eq!(sent.len(), 3);
            assert!(sent[2].contains("Subject: Fwd: More"), "{}", sent[2]);
        }
        assert!(forwarded().await);

        // Another user's mail cannot be forwarded.
        let (status, _, _) = call(&app, "POST", "/api/messages/99999/forward-home", Some(&cookie), None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn selected_mails_are_forwarded_one_by_one() {
        let (app, state) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, cookie, _) = call(&app, "POST", "/api/register", None, Some(admin)).await;
        let cookie = cookie.unwrap();
        let (thread, first, _) = seed_mail(&state, 1).await;
        let db = &state.db;
        let (port, mails) = fake_smtp().await;
        let use_port = async |port: u16| {
            sqlx::query("UPDATE accounts SET smtp_host = '127.0.0.1', smtp_port = ?, password_enc = ?")
                .bind(port)
                .bind(crypto::encrypt(&state.config.master_key, "secret").unwrap())
                .execute(db)
                .await
                .unwrap();
        };
        use_port(port).await;
        // A second mail in the conversation, stored twice.
        for uid in [2, 3] {
            sqlx::query(
                "INSERT INTO messages (user_id, account_id, folder_id, uid, thread_id, message_id, from_addr,
                     subject, date, body_text)
                 VALUES (1, 1, 1, ?, ?, 'm2@example.com', 'bob@example.com', 'Second', 2, 'more words')",
            )
            .bind(uid)
            .bind(thread)
            .execute(db)
            .await
            .unwrap();
        }
        let post = async |path: &str, body: Value| call(&app, "POST", path, Some(&cookie), Some(body)).await;
        let waiting = async || -> i64 {
            sqlx::query_scalar("SELECT COUNT(*) FROM forward_queue")
                .fetch_one(db)
                .await
                .unwrap()
        };
        let time_is_up = async || tokio::time::sleep(std::time::Duration::from_millis(600)).await;
        let send = async || crate::mail::forward::send_queued(&state).await.unwrap();

        // The copy does not count, and a mail selected along with its conversation neither.
        let both = json!({ "thread_ids": [thread], "message_ids": [first] });
        let (_, _, count) = post("/api/mail/forward/count", both).await;
        assert_eq!((&count["all"], &count["newest"]), (&json!(2), &json!(2)));
        let (_, _, count) = post("/api/mail/forward/count", json!({ "thread_ids": [thread] })).await;
        assert_eq!((&count["all"], &count["newest"]), (&json!(2), &json!(1)));

        // Needs a valid address and mail of one's own.
        for to in ["", " , ", "nobody"] {
            let (status, _, _) = post("/api/mail/forward", json!({ "thread_ids": [thread], "to": to })).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{to:?}");
        }
        let (status, _, _) = post(
            "/api/mail/forward",
            json!({ "message_ids": [9999], "to": "eve@example.net" }),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        // Undone in time: nothing goes out.
        let all = json!({ "thread_ids": [thread], "to": "Eve <eve@example.net>; max@example.net" });
        let (status, _, answer) = post("/api/mail/forward", all.clone()).await;
        assert_eq!(status, StatusCode::OK);
        let undo = format!("/api/undo/{}", answer["undo"].as_str().unwrap());
        assert_eq!(post(&undo, json!({})).await.0, StatusCode::OK);
        time_is_up().await;
        assert_eq!(waiting().await, 0);

        // Two mails, oldest first, each to everyone named and answered to its own sender.
        let (_, _, answer) = post("/api/mail/forward", all.clone()).await;
        assert_eq!(answer["mails"], 2);
        assert_eq!(answer["to"], "eve@example.net, max@example.net");
        time_is_up().await;
        send().await;
        {
            let sent = mails.lock().unwrap();
            assert_eq!(sent.len(), 2, "{sent:?}");
            for (mail, subject, from) in [
                (&sent[0], "Subject: Fwd: Secret", "Reply-To: anna@example.com"),
                (&sent[1], "Subject: Fwd: Second", "Reply-To: bob@example.com"),
            ] {
                assert!(mail.contains(subject) && mail.contains(from), "{mail}");
                assert!(mail.contains("To: eve@example.net, max@example.net"), "{mail}");
            }
        }
        assert_eq!(waiting().await, 0);
        let marks: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM home_forwards")
            .fetch_one(db)
            .await
            .unwrap();
        assert_eq!(marks, 0, "the Home forwarding is not told");

        // Only the newest mail, and a mail server that is away at first.
        use_port(1).await;
        let newest = json!({ "thread_ids": [thread], "to": "eve@example.net", "newest_only": true });
        let (_, _, answer) = post("/api/mail/forward", newest).await;
        assert_eq!(answer["mails"], 1);
        time_is_up().await;
        send().await;
        assert_eq!((waiting().await, mails.lock().unwrap().len()), (1, 2));
        use_port(port).await;
        send().await;
        assert_eq!(waiting().await, 0);
        assert!(mails.lock().unwrap()[2].contains("Subject: Fwd: Second"));

        // Not away but for too long: given up.
        use_port(1).await;
        post("/api/mail/forward", all).await;
        time_is_up().await;
        sqlx::query("UPDATE forward_queue SET added_at = 1")
            .execute(db)
            .await
            .unwrap();
        send().await;
        assert_eq!((waiting().await, mails.lock().unwrap().len()), (0, 3));
    }

    #[tokio::test]
    async fn new_mail_in_home_is_summarized_by_the_local_model() {
        use axum::Json;
        use std::sync::{Arc, Mutex};

        // A stand-in for Ollama: lists one model and answers every chat with the same sentence,
        // remembering what it was asked.
        let asked: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
        let seen = asked.clone();
        let ollama = Router::new()
            .route(
                "/api/tags",
                axum::routing::get(|| async { Json(json!({ "models": [{ "name": "tiny:1b" }] })) }),
            )
            .route(
                "/api/chat",
                axum::routing::post(move |Json(body): Json<Value>| {
                    let seen = seen.clone();
                    async move {
                        seen.lock().unwrap().push(body);
                        Json(json!({ "message": { "content": "<think>hm</think> Anna shares confidential words." } }))
                    }
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, ollama).await.unwrap() });

        let (app, state) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, cookie, _) = call(&app, "POST", "/api/register", None, Some(admin)).await;
        let cookie = cookie.unwrap();
        let (thread, message, sender) = seed_mail(&state, 1).await;
        let db = &state.db;
        sqlx::query("UPDATE messages SET seen = 0, date = unixepoch(), from_name = 'Anna'")
            .execute(db)
            .await
            .unwrap();
        let entries = async || -> Vec<Value> {
            let (_, _, briefing) = call(&app, "GET", "/api/briefing", Some(&cookie), None).await;
            briefing["entries"].as_array().unwrap().clone()
        };

        // Off until an address and a model are set; an unscreened sender's mail is never due.
        assert!(entries().await.is_empty());
        let (_, _, models) = call(
            &app,
            "POST",
            "/api/settings/ai/models",
            Some(&cookie),
            Some(json!({ "url": url })),
        )
        .await;
        assert_eq!(models["models"], json!(["tiny:1b"]));
        let setting = json!({ "url": url, "model": "tiny:1b", "language": "German" });
        let (status, _, _) = call(&app, "PUT", "/api/settings/ai", Some(&cookie), Some(setting.clone())).await;
        assert_eq!(status, StatusCode::OK);
        crate::mail::summary::round(&state).await.unwrap();
        assert!(
            asked.lock().unwrap().is_empty(),
            "the sender is still waiting in the Screener"
        );
        assert!(entries().await.is_empty());

        // Let into Home: the mail is in the briefing, first as pending, then with its summary.
        sqlx::query("UPDATE senders SET category = 'important' WHERE id = ?")
            .bind(sender)
            .execute(db)
            .await
            .unwrap();
        let pending = entries().await;
        assert_eq!((pending.len(), pending[0]["pending"].as_bool()), (1, Some(true)));
        crate::mail::summary::round(&state).await.unwrap();
        let done = entries().await;
        assert_eq!(
            done[0]["summary"], "Anna shares confidential words.",
            "reasoning is cut off"
        );
        assert_eq!(
            (done[0]["thread_id"].as_i64(), done[0]["message_id"].as_i64()),
            (Some(thread), Some(message))
        );
        {
            let asked = asked.lock().unwrap();
            assert_eq!(asked.len(), 1);
            let (system, mail) = (&asked[0]["messages"][0]["content"], &asked[0]["messages"][1]["content"]);
            assert!(system.as_str().unwrap().contains("Answer in German"));
            assert!(
                mail.as_str().unwrap().contains("confidential words")
                    && mail.as_str().unwrap().contains("Subject: Secret")
            );
            assert_eq!(
                (&asked[0]["model"], &asked[0]["stream"]),
                (&json!("tiny:1b"), &json!(false))
            );
        }
        // Made once: another round asks nothing.
        crate::mail::summary::round(&state).await.unwrap();
        assert_eq!(asked.lock().unwrap().len(), 1);

        // Read mail leaves the briefing. Other users see only their own, and cannot set the model.
        sqlx::query("UPDATE messages SET seen = 1").execute(db).await.unwrap();
        assert!(entries().await.is_empty());
        let other = json!({ "email": "other@example.org", "password": "password2" });
        call(&app, "POST", "/api/users", Some(&cookie), Some(other.clone())).await;
        let (_, other_cookie, _) = call(&app, "POST", "/api/login", None, Some(other)).await;
        let (status, _, _) = call(&app, "PUT", "/api/settings/ai", other_cookie.as_deref(), Some(setting)).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (_, _, theirs) = call(&app, "GET", "/api/settings/ai", other_cookie.as_deref(), None).await;
        assert_eq!(
            (theirs["on"].as_bool(), theirs.get("url")),
            (Some(true), None),
            "on, but not where"
        );
        let bad = json!({ "url": "file:///etc/passwd", "model": "x", "language": "English" });
        let (status, _, _) = call(&app, "PUT", "/api/settings/ai", Some(&cookie), Some(bad)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);

        // An older mail, opened long after it arrived, shows the summary that was written for it.
        sqlx::query("UPDATE messages SET seen = 1, date = unixepoch() - 60 * 24 * 3600")
            .execute(db)
            .await
            .unwrap();
        let (_, _, briefing) = call(&app, "GET", "/api/briefing", Some(&cookie), None).await;
        assert!(
            briefing["entries"].as_array().unwrap().is_empty(),
            "old, read mail is not in the briefing"
        );
        let (_, _, opened) = call(&app, "GET", &format!("/api/threads/{thread}"), Some(&cookie), None).await;
        assert_eq!(
            opened["messages"][0]["summary"]["text"], "Anna shares confidential words.",
            "the conversation carries the summary of its newest mail"
        );
        let (_, _, single) = call(&app, "GET", &format!("/api/messages/{message}"), Some(&cookie), None).await;
        assert_eq!(single["summary"]["text"], "Anna shares confidential words.");
        assert_eq!(single["summary"]["message_id"].as_i64(), Some(message));
        let (_, _, own) = call(
            &app,
            "GET",
            &format!("/api/threads/{thread}/summary"),
            Some(&cookie),
            None,
        )
        .await;
        assert_eq!(
            (own["on"].as_bool(), own["found"].as_bool(), own["text"].as_str()),
            (Some(true), Some(true), Some("Anna shares confidential words."))
        );

        // A conversation the model never got to says so instead of pretending to have one, and
        // another user's conversation is not theirs to ask about.
        let quiet_thread: i64 = sqlx::query_scalar(
            "INSERT INTO threads (user_id, subject, sender_id) VALUES (1, 'Never summarized', ?) RETURNING id",
        )
        .bind(sender)
        .fetch_one(db)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO messages (user_id, account_id, folder_id, uid, thread_id, sender_id, message_id,
                 from_addr, subject, date, body_text)
             VALUES (1, 1, 1, 9, ?, ?, 'm2@example.com', 'anna@example.com', 'Never summarized',
                     unixepoch() - 60 * 24 * 3600, 'nothing to say')",
        )
        .bind(quiet_thread)
        .bind(sender)
        .execute(db)
        .await
        .unwrap();
        let (_, _, none) = call(
            &app,
            "GET",
            &format!("/api/threads/{quiet_thread}/summary"),
            Some(&cookie),
            None,
        )
        .await;
        assert_eq!(
            (none["on"].as_bool(), none["found"].as_bool()),
            (Some(true), Some(false))
        );
        let (status, _, _) = call(
            &app,
            "GET",
            &format!("/api/threads/{thread}/summary"),
            other_cookie.as_deref(),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "not this user's conversation");
        let (_, _, theirs) = call(&app, "GET", &format!("/api/threads/{thread}"), Some(&cookie), None).await;
        assert!(theirs["messages"][0].get("summary").is_some());

        // With summaries off, no conversation carries one.
        sqlx::query("UPDATE ai_settings SET url = '' WHERE id = 1")
            .execute(db)
            .await
            .unwrap();
        let (_, _, off) = call(&app, "GET", &format!("/api/threads/{thread}"), Some(&cookie), None).await;
        assert!(
            off["messages"][0].get("summary").is_none(),
            "no summaries written: nothing to show"
        );
        let (_, _, off) = call(
            &app,
            "GET",
            &format!("/api/threads/{thread}/summary"),
            Some(&cookie),
            None,
        )
        .await;
        assert_eq!(
            (off["on"].as_bool(), off["found"].as_bool()),
            (Some(false), Some(false))
        );
    }

    #[tokio::test]
    async fn archiving_moves_a_conversation_to_the_archive_list() {
        let (app, state) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, cookie, _) = call(&app, "POST", "/api/register", None, Some(admin)).await;
        let cookie = cookie.unwrap();
        let (thread, message, sender) = seed_mail(&state, 1).await;
        let db = &state.db;
        sqlx::query("UPDATE senders SET category = 'important' WHERE id = ?")
            .bind(sender)
            .execute(db)
            .await
            .unwrap();
        let listed = async |mailbox: &str| -> usize {
            let path = format!("/api/threads?box={mailbox}");
            let (_, _, body) = call(&app, "GET", &path, Some(&cookie), None).await;
            body.as_array().unwrap().len()
        };
        let role = async || -> String {
            sqlx::query_scalar("SELECT f.role FROM messages m JOIN folders f ON f.id = m.folder_id WHERE m.id = ?")
                .bind(message)
                .fetch_one(db)
                .await
                .unwrap()
        };
        let archive = json!({ "action": "archive", "thread_ids": [thread] });
        assert_eq!((listed("important").await, listed("archive").await), (1, 0));

        // No Archive folder known: refuse and change nothing.
        let (status, _, body) = call(&app, "POST", "/api/mail/actions", Some(&cookie), Some(archive.clone())).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(body["error"].as_str().unwrap().contains("No Archive folder"));
        assert_eq!(role().await, "inbox");

        // A mail server that accepts the connection and then says nothing: the move stays pending,
        // so what the lists show right after archiving can be checked without a race.
        let silent = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        sqlx::query(
            "UPDATE accounts SET archive_folder = 'Archive', imap_host = '127.0.0.1', imap_port = ?, password_enc = ?",
        )
        .bind(silent.local_addr().unwrap().port())
        .bind(crypto::encrypt(&state.config.master_key, "secret").unwrap())
        .execute(db)
        .await
        .unwrap();
        let (status, _, body) = call(&app, "POST", "/api/mail/actions", Some(&cookie), Some(archive.clone())).await;
        assert_eq!((status, body["affected"].as_i64()), (StatusCode::OK, Some(1)));
        assert_eq!(role().await, "archive");
        assert_eq!((listed("important").await, listed("archive").await), (0, 1));
        let (_, _, page) = call(&app, "GET", "/api/feed?box=archive", Some(&cookie), None).await;
        assert_eq!(page.as_array().unwrap().len(), 1);
        let (_, _, page) = call(&app, "GET", "/api/feed?box=important", Some(&cookie), None).await;
        assert_eq!(page.as_array().unwrap().len(), 0);
        // Archiving again is a no-op: the mail is no longer in the inbox.
        let (_, _, body) = call(&app, "POST", "/api/mail/actions", Some(&cookie), Some(archive)).await;
        assert_eq!(body["affected"], 0);
    }

    #[tokio::test]
    async fn archiving_is_undone_when_the_mail_server_cannot_be_reached() {
        let (app, state) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, cookie, _) = call(&app, "POST", "/api/register", None, Some(admin)).await;
        let cookie = cookie.unwrap();
        let (thread, message, _) = seed_mail(&state, 1).await;
        let db = &state.db;
        // A port nothing listens on: the connection is refused at once.
        let closed = {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            listener.local_addr().unwrap().port()
        };
        sqlx::query(
            "UPDATE accounts SET archive_folder = 'Archive', imap_host = '127.0.0.1', imap_port = ?, password_enc = ?",
        )
        .bind(closed)
        .bind(crypto::encrypt(&state.config.master_key, "secret").unwrap())
        .execute(db)
        .await
        .unwrap();
        let archive = json!({ "action": "archive", "thread_ids": [thread] });
        let (status, _, _) = call(&app, "POST", "/api/mail/actions", Some(&cookie), Some(archive)).await;
        assert_eq!(status, StatusCode::OK);

        let mut state_now = (String::new(), None::<i64>);
        for _ in 0..100 {
            state_now = sqlx::query_as(
                "SELECT f.role, m.uid FROM messages m JOIN folders f ON f.id = m.folder_id WHERE m.id = ?",
            )
            .bind(message)
            .fetch_one(db)
            .await
            .unwrap();
            if state_now.0 == "inbox" {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        assert_eq!(
            state_now,
            ("inbox".to_string(), Some(1)),
            "mail is back in the inbox with its UID"
        );
    }

    #[tokio::test]
    async fn requests_from_a_mail_cannot_change_anything() {
        let (app, state) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, cookie, _) = call(&app, "POST", "/api/register", None, Some(admin)).await;
        let cookie = cookie.unwrap();
        let (thread, message, _) = seed_mail(&state, 1).await;

        // A request the page itself makes carries the token and works: marking seen, a draft, and
        // the whole installation as a download.
        let (status, _, body) = call(
            &app,
            "POST",
            "/api/mail/actions",
            Some(&cookie),
            Some(json!({ "action": "read", "thread_ids": [thread] })),
        )
        .await;
        assert_eq!((status, body["affected"].as_i64()), (StatusCode::OK, Some(1)));
        sqlx::query("UPDATE senders SET category = 'important'")
            .execute(&state.db)
            .await
            .unwrap();
        let raw = b"From: Jane <jane@example.org>\r\nSubject: Secret\r\n\r\nFrom the start\r\n";
        let path = state.raw_path(1, message);
        tokio::fs::create_dir_all(path.parent().unwrap()).await.unwrap();
        tokio::fs::write(&path, raw).await.unwrap();
        let (status, _, _) = call(&app, "GET", "/api/export/mail?box=important", Some(&cookie), None).await;
        assert_eq!(
            status,
            StatusCode::OK,
            "exporting a list is what the settings page offers"
        );

        // The same requests without the token, as a mail frame or another site would make them.
        let (status, _) = call_raw(
            &app.router,
            "POST",
            "/api/mail/actions",
            Some(&cookie),
            Some(json!({ "action": "trash", "thread_ids": [thread] })),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "changing mail needs the token");
        let (status, _) = call_raw(
            &app.router,
            "GET",
            "/api/export/mail?box=important",
            Some(&cookie),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "exporting everything needs the token");
        let (status, _) = call_raw(
            &app.router,
            "GET",
            &format!("/api/messages/{message}/attachments/0/pdf"),
            Some(&cookie),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "converting a document needs the token");

        // A wrong token is no better than none, and another session's token does not do either.
        let trashing = || {
            Request::builder()
                .method("POST")
                .uri("/api/mail/actions")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "action": "trash", "thread_ids": [thread] }).to_string(),
                ))
                .unwrap()
        };
        let mut wrong = trashing();
        wrong.headers_mut().insert(header::COOKIE, cookie.parse().unwrap());
        wrong
            .headers_mut()
            .insert("x-portier-token", "not the token".parse().unwrap());
        assert_eq!(
            app.router.clone().oneshot(wrong).await.unwrap().status(),
            StatusCode::FORBIDDEN
        );
        let bob = json!({ "email": "bob@example.org", "password": "password2" });
        call(&app, "POST", "/api/users", Some(&cookie), Some(bob.clone())).await;
        let (_, bob_cookie, _) = call(&app, "POST", "/api/login", None, Some(bob)).await;
        let bob_cookie = bob_cookie.unwrap();
        let other = app.token_of(&bob_cookie).await.unwrap();
        let mut theirs = trashing();
        theirs.headers_mut().insert(header::COOKIE, cookie.parse().unwrap());
        theirs.headers_mut().insert("x-portier-token", other.parse().unwrap());
        assert_eq!(
            app.router.clone().oneshot(theirs).await.unwrap().status(),
            StatusCode::FORBIDDEN,
            "another session's token is not this session's"
        );

        // Reads that change nothing and cost nothing stay as they were.
        let (status, _, _) = call(&app, "GET", "/api/threads?box=important", Some(&cookie), None).await;
        assert_eq!(status, StatusCode::OK);
        let (status, _, _) = call(&app, "GET", "/api/messages/1", Some(&cookie), None).await;
        assert_eq!(status, StatusCode::OK, "reading a mail stays open to the session");
    }

    #[tokio::test]
    async fn a_mail_that_cannot_be_read_does_not_hold_up_the_others() {
        // What the sync does with a message it cannot parse: the row is not written, and the same
        // bytes are not fetched again on every pass. The rest of the pass is untouched.
        let (app, state) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        call(&app, "POST", "/api/register", None, Some(admin)).await;
        let (_, _, sender) = seed_mail(&state, 1).await;
        let folder: i64 = sqlx::query_scalar("SELECT id FROM folders WHERE role = 'inbox'")
            .fetch_one(&state.db)
            .await
            .unwrap();

        // A body the parser refuses: no headers at all, no message in it.
        let account = crate::mail::sync::load_account(&state, 1).await.unwrap().unwrap();
        let folder_row = crate::models::Folder {
            id: folder,
            name: "INBOX".into(),
            role: "inbox".into(),
        };
        let stored = crate::mail::store::store_message(&state, &account, &folder_row, Some(50), false, false, &[])
            .await
            .unwrap();
        assert!(stored.is_none(), "an unreadable message stores nothing");

        // What the folder keeps about it is a note of its UID, so the next pass skips it.
        crate::mail::sync::remember_unreadable_test(&state, folder, &[50])
            .await
            .unwrap();
        let remembered: Vec<i64> = sqlx::query_scalar("SELECT uid FROM sync_errors WHERE folder_id = ?")
            .bind(folder)
            .fetch_all(&state.db)
            .await
            .unwrap();
        assert_eq!(remembered, [50]);

        // The mail it could read is still there, and readable.
        let (_, _, message) = call(&app, "GET", "/api/messages/1", Some(&cookie_of(&state).await), None).await;
        assert_eq!(message["subject"], "Secret");
        let _ = sender;
    }

    #[tokio::test]
    async fn an_interrupted_send_is_not_sent_a_second_time() {
        let (app, state) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, cookie, _) = call(&app, "POST", "/api/register", None, Some(admin)).await;
        let cookie = cookie.unwrap();
        seed_mail(&state, 1).await;
        // Nothing listens there, so the attempt fails at once rather than sending anything.
        sqlx::query("UPDATE accounts SET smtp_host = '127.0.0.1', smtp_port = 1, password_enc = ?")
            .bind(crypto::encrypt(&state.config.master_key, "secret").unwrap())
            .execute(&state.db)
            .await
            .unwrap();
        let (_, _, created) = call(
            &app,
            "POST",
            "/api/drafts",
            Some(&cookie),
            Some(json!({ "kind": "new" })),
        )
        .await;
        let id = created["id"].as_i64().unwrap();
        let path = format!("/api/drafts/{id}");
        let draft = json!({ "account_id": 1, "to_addrs": "anna@example.com", "cc_addrs": "", "bcc_addrs": "",
            "subject": "Hello", "body_html": "<p>Hi</p>", "forward_attachments": false, "include_quote": false });
        call(&app, "PUT", &path, Some(&cookie), Some(draft)).await;

        // A draft left mid-send, as a crash between handing the mail over and the bookkeeping
        // would leave it: the mark that it may be out is there, the claim is not.
        sqlx::query("UPDATE drafts SET sending_at = NULL, sent_at = ? WHERE id = ?")
            .bind(crate::state::now())
            .bind(id)
            .execute(&state.db)
            .await
            .unwrap();
        crate::startup_bookkeeping(&state.db).await.unwrap();

        // It is a draft again, so it can be looked at — and it says what is uncertain about it.
        let (status, _, detail) = call(&app, "GET", &path, Some(&cookie), None).await;
        assert_eq!(status, StatusCode::OK, "the draft is not hidden");
        let reason = detail["draft"]["last_error"].as_str().unwrap_or_default();
        assert!(
            reason.contains("may already have gone out"),
            "the reason says the mail may be out: {reason}"
        );
        assert!(detail["draft"]["sent_at"].as_i64().is_some(), "the mark is kept");

        // What was interrupted is not tried again; a draft written and sent from here goes out.
        sqlx::query("UPDATE drafts SET sent_at = NULL, sending_at = NULL WHERE id = ?")
            .bind(id)
            .execute(&state.db)
            .await
            .unwrap();
        let (status, _, _) = call(&app, "POST", &format!("{path}/send"), Some(&cookie), None).await;
        assert_eq!(status, StatusCode::OK);
        let marked: Option<i64> = sqlx::query_scalar("SELECT sent_at FROM drafts WHERE id = ?")
            .bind(id)
            .fetch_one(&state.db)
            .await
            .unwrap();
        assert!(marked.is_some(), "the claim marks the mail as possibly out");
    }

    #[tokio::test]
    async fn a_backup_folder_that_is_the_stored_mail_is_refused() {
        let (app, state) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, cookie, _) = call(&app, "POST", "/api/register", None, Some(admin)).await;
        let cookie = cookie.unwrap();
        let data = &state.config.data_dir;
        let mail = data.join("mail");
        let elsewhere = std::env::temp_dir().join(format!("portier-backup-{}", crypto::random_token()));

        for folder in [&mail, &data.join(".").join("mail"), &data.join("drafts"), &elsewhere] {
            let (status, _, _) = call(
                &app,
                "PUT",
                "/api/backup",
                Some(&cookie),
                Some(json!({ "dir": folder.to_string_lossy() })),
            )
            .await;
            let expected = if folder == &elsewhere {
                StatusCode::OK
            } else {
                StatusCode::BAD_REQUEST
            };
            assert_eq!(status, expected, "{}", folder.display());
        }
        // The folder that was accepted got a backup named like the server's own.
        let written: Vec<String> = std::fs::read_dir(&elsewhere)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(
            written
                .iter()
                .any(|name| name.starts_with("portier-") && name.ends_with(".tar.gz")),
            "a backup was written: {written:?}"
        );
        let _ = std::fs::remove_dir_all(&elsewhere);
    }

    #[tokio::test]
    async fn a_changed_password_ends_the_other_sessions() {
        let (app, state) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, cookie, _) = call(&app, "POST", "/api/register", None, Some(admin)).await;
        let cookie = cookie.unwrap();
        // The same user signed in a second time, as on another machine.
        let (_, second, _) = call(
            &app,
            "POST",
            "/api/login",
            None,
            Some(json!({ "email": "admin@example.org", "password": "password1" })),
        )
        .await;
        let second = second.unwrap();
        assert_eq!(
            call(&app, "GET", "/api/me", Some(&second), None).await.2["user"]["email"],
            "admin@example.org"
        );

        let (status, renewed, answer) = call(
            &app,
            "POST",
            "/api/password",
            Some(&cookie),
            Some(json!({ "current": "password1", "new": "password2" })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        // The session that changed the password goes on under a new cookie, with a fresh token for
        // the page to use; every other session is over.
        let renewed = renewed.expect("a new session cookie");
        assert_ne!(renewed, cookie, "the session is renewed, not reused");
        assert!(answer["token"].as_str().is_some_and(|token| !token.is_empty()));
        assert!(call(&app, "GET", "/api/me", Some(&renewed), None).await.2["user"].is_object());
        assert_eq!(
            call_raw(&app.router, "GET", "/api/me", Some(&second), None).await.1["user"],
            Value::Null,
            "the other session is over"
        );
        assert_eq!(
            call_raw(&app.router, "GET", "/api/me", Some(&cookie), None).await.1["user"],
            Value::Null,
            "the session it was changed from is over too"
        );
        let _ = &state;
    }

    #[tokio::test]
    async fn guessing_a_password_is_slowed_down() {
        let (app, _state) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        call(&app, "POST", "/api/register", None, Some(admin)).await;
        let wrong = json!({ "email": "admin@example.org", "password": "not the password" });
        let mut refused = 0;
        for _ in 0..20 {
            if call(&app, "POST", "/api/login", None, Some(wrong.clone())).await.0 == StatusCode::TOO_MANY_REQUESTS {
                refused += 1;
            }
        }
        assert!(refused > 0, "after enough failures the address is made to wait");
        // The right password does not help while the address is held back, and nothing leaks about
        // whether the address exists: both failures look the same.
        let (status, _, body) = call(
            &app,
            "POST",
            "/api/login",
            None,
            Some(json!({ "email": "admin@example.org", "password": "password1" })),
        )
        .await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
        assert!(body["error"].as_str().unwrap().contains("Too many attempts"));
        let (status, _, body) = call(
            &app,
            "POST",
            "/api/login",
            None,
            Some(json!({ "email": "nobody@example.org", "password": "whatever1" })),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"], "wrong email or password", "no word about the address");
    }

    /// The cookie of the first user of a test installation.
    async fn cookie_of(state: &AppState) -> String {
        let token: String = sqlx::query_scalar("SELECT token FROM sessions ORDER BY rowid LIMIT 1")
            .fetch_one(&state.db)
            .await
            .unwrap();
        format!("{}={token}", crate::auth::COOKIE_NAME)
    }

    #[tokio::test]
    async fn settings_travel_in_a_file_and_mail_leaves_as_files() {
        let (app, state) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, cookie, _) = call(&app, "POST", "/api/register", None, Some(admin)).await;
        let cookie = cookie.unwrap();
        let (thread, message, sender) = seed_mail(&state, 1).await;
        let db = &state.db;
        sqlx::query("UPDATE senders SET category = 'feed', show_images = 1 WHERE id = ?")
            .bind(sender)
            .execute(db)
            .await
            .unwrap();
        sqlx::query("UPDATE threads SET note = 'call back' WHERE id = ?")
            .bind(thread)
            .execute(db)
            .await
            .unwrap();
        let group = json!({ "name": "Board", "members": "anna@example.org" });
        call(&app, "POST", "/api/groups", Some(&cookie), Some(group)).await;
        let search = json!({ "name": "Invoices", "query": "invoice" });
        call(&app, "POST", "/api/searches", Some(&cookie), Some(search)).await;
        let template = json!({ "name": "Thanks", "body_html": "<p>Thank you, {first name}!</p>" });
        call(&app, "POST", "/api/templates", Some(&cookie), Some(template)).await;

        let (status, _, file) = call(&app, "GET", "/api/export/settings", Some(&cookie), None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(file["portier_settings"], 1);
        assert_eq!(
            (&file["senders"][0]["category"], &file["senders"][0]["show_images"]),
            (&json!("feed"), &json!(true))
        );
        assert_eq!(
            file["groups"],
            json!([{ "name": "Board", "members": "anna@example.org" }])
        );
        assert_eq!(file["templates"][0]["name"], "Thanks");
        assert_eq!(file["notes"][0]["note"], "call back");
        assert!(
            file.get("accounts").is_none() && !file.to_string().contains("password"),
            "no accounts, no passwords"
        );

        // Another user takes the file in: decisions, group and search arrive; the note has no
        // mail to sit on there and is counted as such.
        let other = json!({ "email": "other@example.org", "password": "password2" });
        call(&app, "POST", "/api/users", Some(&cookie), Some(other.clone())).await;
        let (_, other_cookie, _) = call(&app, "POST", "/api/login", None, Some(other)).await;
        let other_cookie = other_cookie.as_deref();
        let (status, _, taken) = call(&app, "POST", "/api/import/settings", other_cookie, Some(file.clone())).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            (&taken["senders"], &taken["groups"], &taken["saved_searches"]),
            (&json!(1), &json!(1), &json!(1))
        );
        assert_eq!((&taken["notes"], &taken["notes_without_mail"]), (&json!(0), &json!(1)));
        assert_eq!(taken["templates"], 1);
        let (_, _, theirs) = call(&app, "GET", "/api/templates", other_cookie, None).await;
        assert_eq!(theirs[0]["body_html"], "<p>Thank you, {first name}!</p>");
        let (_, _, theirs) = call(&app, "GET", "/api/groups", other_cookie, None).await;
        assert_eq!(theirs[0]["name"], "Board");
        let waiting: Option<String> = sqlx::query_scalar("SELECT category FROM senders WHERE user_id = 2")
            .fetch_one(db)
            .await
            .unwrap();
        assert_eq!(waiting.as_deref(), Some("feed"), "decided before the sender ever wrote");

        // Taking the own file in again changes nothing and doubles nothing; a lost note comes back.
        sqlx::query("UPDATE threads SET note = ''").execute(db).await.unwrap();
        let (_, _, again) = call(&app, "POST", "/api/import/settings", Some(&cookie), Some(file)).await;
        assert_eq!((&again["notes"], &again["problems"]), (&json!(1), &json!([])));
        let note: String = sqlx::query_scalar("SELECT note FROM threads WHERE id = ?")
            .bind(thread)
            .fetch_one(db)
            .await
            .unwrap();
        assert_eq!(note, "call back");
        let (_, _, groups) = call(&app, "GET", "/api/groups", Some(&cookie), None).await;
        let (_, _, searches) = call(&app, "GET", "/api/searches", Some(&cookie), None).await;
        assert_eq!(
            (groups.as_array().unwrap().len(), searches.as_array().unwrap().len()),
            (1, 1)
        );
        let wrong = json!({ "portier_settings": 99 });
        let (status, _, _) = call(&app, "POST", "/api/import/settings", Some(&cookie), Some(wrong)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);

        // Mail as files: one mail, one conversation, a list; never another user's.
        let raw = b"From: Jane <jane@example.org>\r\nSubject: Secret\r\n\r\nFrom the start\r\n";
        let path = state.raw_path(1, message);
        tokio::fs::create_dir_all(path.parent().unwrap()).await.unwrap();
        tokio::fs::write(&path, raw).await.unwrap();
        let download = async |path: String, cookie: Option<&str>| {
            let mut request = Request::builder().method("GET").uri(path);
            if let Some(cookie) = cookie {
                request = request.header("cookie", cookie);
                if let Some(token) = app.token_of(cookie).await {
                    request = request.header("x-portier-token", token);
                }
            }
            let response = app
                .router
                .clone()
                .oneshot(request.body(Body::empty()).unwrap())
                .await
                .unwrap();
            let status = response.status();
            let name = response
                .headers()
                .get("content-disposition")
                .map(|value| value.to_str().unwrap().to_string())
                .unwrap_or_default();
            let bytes = response.into_body().collect().await.unwrap().to_bytes();
            (status, name, String::from_utf8_lossy(&bytes).into_owned())
        };
        let (status, name, eml) = download(format!("/api/export/mail?message={message}"), Some(&cookie)).await;
        assert_eq!(
            (status, name.as_str()),
            (StatusCode::OK, "attachment; filename=\"Secret.eml\"")
        );
        assert_eq!(eml.as_bytes(), raw);
        let (status, name, mbox) = download(format!("/api/export/mail?threads={thread}"), Some(&cookie)).await;
        assert_eq!(
            (status, name.as_str()),
            (StatusCode::OK, "attachment; filename=\"Secret.mbox\"")
        );
        assert!(
            mbox.starts_with("From ") && mbox.contains("\n>From the start\n"),
            "{mbox}"
        );
        let (status, _, all) = download("/api/export/mail?box=all".into(), Some(&cookie)).await;
        assert_eq!((status, all.matches("Subject: Secret").count()), (StatusCode::OK, 1));
        let (status, _, _) = download(format!("/api/export/mail?message={message}"), other_cookie).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _, _) = download(format!("/api/export/mail?threads={thread}"), other_cookie).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "nothing of theirs to export");

        // Backups are the administrator's: a download now, and a folder for the daily ones.
        let (status, _, _) = download("/api/backup/download".into(), other_cookie).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, name, _) = download("/api/backup/download".into(), Some(&cookie)).await;
        assert!(
            status == StatusCode::OK && name.contains("portier-") && name.contains(".tar.gz"),
            "{name}"
        );
        let folder = state.config.data_dir.join("backups");
        let set = json!({ "dir": folder });
        let (status, _, saved) = call(&app, "PUT", "/api/backup", Some(&cookie), Some(set)).await;
        assert_eq!(status, StatusCode::OK, "{saved}");
        assert!(saved["last_error"].is_null() && saved["last_at"].is_i64());
        assert_eq!(
            std::fs::read_dir(&folder).unwrap().count(),
            1,
            "the first backup is written at once"
        );
        let relative = json!({ "dir": "backups" });
        let (status, _, _) = call(&app, "PUT", "/api/backup", Some(&cookie), Some(relative)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn groups_of_recipients_are_offered_by_name_when_writing() {
        let (app, state) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, cookie, _) = call(&app, "POST", "/api/register", None, Some(admin)).await;
        let cookie = cookie.unwrap();
        seed_mail(&state, 1).await;

        // Addresses may come with names, on lines or with semicolons; each is kept once, bare.
        let team = json!({ "name": "Board", "members": "Anna <anna@example.org>\nbob@example.org; ANNA@example.org" });
        let (status, _, made) = call(&app, "POST", "/api/groups", Some(&cookie), Some(team.clone())).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(made["members"], "anna@example.org, bob@example.org");
        let id = made["id"].as_i64().unwrap();

        for (bad, why) in [
            (json!({ "name": "", "members": "a@example.org" }), "no name"),
            (
                json!({ "name": "A, B", "members": "a@example.org" }),
                "comma in the name",
            ),
            (json!({ "name": "Empty", "members": " " }), "no member"),
            (
                json!({ "name": "Wrong", "members": "not an address" }),
                "not an address",
            ),
            (
                json!({ "name": "board", "members": "a@example.org" }),
                "name taken, whatever the case",
            ),
        ] {
            let (status, _, _) = call(&app, "POST", "/api/groups", Some(&cookie), Some(bad)).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{why}");
        }

        // The composer's suggestions: the group first, standing for its addresses.
        let (_, _, found) = call(&app, "GET", "/api/contacts?q=boa", Some(&cookie), None).await;
        assert_eq!(found[0]["name"], "Board");
        assert_eq!(found[0]["address"], "anna@example.org, bob@example.org");
        assert_eq!(found[0]["group"], true);
        let (_, _, found) = call(&app, "GET", "/api/contacts?q=zzz", Some(&cookie), None).await;
        assert_eq!(found, json!([]));

        let path = format!("/api/groups/{id}");
        let renamed = json!({ "name": "Directors", "members": "carol@example.org" });
        let (status, _, _) = call(&app, "PUT", &path, Some(&cookie), Some(renamed)).await;
        assert_eq!(status, StatusCode::OK);
        let (_, _, listed) = call(&app, "GET", "/api/groups", Some(&cookie), None).await;
        assert_eq!(
            listed,
            json!([{ "id": id, "name": "Directors", "members": "carol@example.org" }])
        );

        // Another user neither sees nor changes it.
        let other = json!({ "email": "other@example.org", "password": "password2" });
        call(&app, "POST", "/api/users", Some(&cookie), Some(other.clone())).await;
        let (_, other_cookie, _) = call(&app, "POST", "/api/login", None, Some(other)).await;
        let other_cookie = other_cookie.as_deref();
        let (_, _, theirs) = call(&app, "GET", "/api/groups", other_cookie, None).await;
        assert_eq!(theirs, json!([]));
        let (_, _, found) = call(&app, "GET", "/api/contacts?q=dir", other_cookie, None).await;
        assert_eq!(found, json!([]));
        let (status, _, _) = call(&app, "DELETE", &path, other_cookie, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        let (status, _, _) = call(&app, "DELETE", &path, Some(&cookie), None).await;
        assert_eq!(status, StatusCode::OK);
        let (_, _, listed) = call(&app, "GET", "/api/groups", Some(&cookie), None).await;
        assert_eq!(listed, json!([]));
    }

    #[tokio::test]
    async fn templates_are_kept_per_user_with_their_text_cleaned() {
        let (app, _state) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, cookie, _) = call(&app, "POST", "/api/register", None, Some(admin)).await;
        let cookie = cookie.unwrap();

        // Script never makes it into a template; the placeholders stay as they are.
        let thanks = json!({
            "name": " Thanks ",
            "body_html": "<p>Dear {first name},</p><script>alert(1)</script><p><strong>thank you</strong> ({date})</p>"
        });
        let (status, _, made) = call(&app, "POST", "/api/templates", Some(&cookie), Some(thanks)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(made["name"], "Thanks");
        assert_eq!(
            made["body_html"],
            "<p>Dear {first name},</p><p><strong>thank you</strong> ({date})</p>"
        );
        let id = made["id"].as_i64().unwrap();

        for (bad, why) in [
            (json!({ "name": "", "body_html": "<p>x</p>" }), "no name"),
            (json!({ "name": "Empty", "body_html": "<p> </p>" }), "no text"),
            (
                json!({ "name": "thanks", "body_html": "<p>x</p>" }),
                "name taken, whatever the case",
            ),
            (
                json!({ "name": "Huge", "body_html": "x".repeat(super::templates::MAX_BODY + 1) }),
                "too long",
            ),
        ] {
            let (status, _, _) = call(&app, "POST", "/api/templates", Some(&cookie), Some(bad)).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{why}");
        }

        let path = format!("/api/templates/{id}");
        let changed = json!({ "name": "Regards", "body_html": "<p>Kind regards</p>" });
        let (status, _, _) = call(&app, "PUT", &path, Some(&cookie), Some(changed)).await;
        assert_eq!(status, StatusCode::OK);
        let (_, _, listed) = call(&app, "GET", "/api/templates", Some(&cookie), None).await;
        assert_eq!(
            listed,
            json!([{ "id": id, "name": "Regards", "body_html": "<p>Kind regards</p>" }])
        );

        // Another user neither sees nor changes it.
        let other = json!({ "email": "other@example.org", "password": "password2" });
        call(&app, "POST", "/api/users", Some(&cookie), Some(other.clone())).await;
        let (_, other_cookie, _) = call(&app, "POST", "/api/login", None, Some(other)).await;
        let other_cookie = other_cookie.as_deref();
        let (_, _, theirs) = call(&app, "GET", "/api/templates", other_cookie, None).await;
        assert_eq!(theirs, json!([]));
        let (status, _, _) = call(&app, "DELETE", &path, other_cookie, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        let (status, _, _) = call(&app, "DELETE", &path, Some(&cookie), None).await;
        assert_eq!(status, StatusCode::OK);
        let (_, _, listed) = call(&app, "GET", "/api/templates", Some(&cookie), None).await;
        assert_eq!(listed, json!([]));
    }

    #[tokio::test]
    async fn saved_searches_are_per_user_and_count_unread_matches() {
        let (app, state) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, cookie, _) = call(&app, "POST", "/api/register", None, Some(admin)).await;
        let cookie = cookie.unwrap();
        let bob = json!({ "email": "bob@example.org", "password": "password2" });
        call(&app, "POST", "/api/users", Some(&cookie), Some(bob.clone())).await;
        let (_, bob_cookie, _) = call(&app, "POST", "/api/login", None, Some(bob)).await;
        let bob_cookie = bob_cookie.unwrap();
        // One unread mail from anna@example.com with subject "Secret".
        let (thread, _, _) = seed_mail(&state, 1).await;

        let save = async |who: &str, name: &str, query: &str| {
            let body = json!({ "name": name, "query": query });
            call(&app, "POST", "/api/searches", Some(who), Some(body)).await
        };
        let (status, _, saved) = save(&cookie, "  From Anna ", "from:anna").await;
        assert_eq!(status, StatusCode::OK);
        let id = saved["id"].as_i64().unwrap();
        save(&cookie, "Nobody", "from:nobody").await;
        save(&cookie, "words", "confidential subject:secret").await;

        // Refused: no name, nothing to search for, a date that cannot be read.
        for (name, query) in [("", "from:anna"), ("Empty", "   "), ("Bad date", "received:sometime")] {
            let (status, _, _) = save(&cookie, name, query).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{name:?} {query:?}");
        }

        // Listed by name, each with the unread mails it finds.
        let (_, _, list) = call(&app, "GET", "/api/searches", Some(&cookie), None).await;
        let summary: Vec<(&str, &str, i64)> = list
            .as_array()
            .unwrap()
            .iter()
            .map(|s| {
                (
                    s["name"].as_str().unwrap(),
                    s["query"].as_str().unwrap(),
                    s["unread"].as_i64().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                ("From Anna", "from:anna", 1),
                ("Nobody", "from:nobody", 0),
                ("words", "confidential subject:secret", 1)
            ]
        );

        // Reading the mail brings the counts down.
        let read = json!({ "action": "read", "thread_ids": [thread] });
        call(&app, "POST", "/api/mail/actions", Some(&cookie), Some(read)).await;
        let (_, _, list) = call(&app, "GET", "/api/searches", Some(&cookie), None).await;
        assert!(list.as_array().unwrap().iter().all(|s| s["unread"] == 0));

        // Another user sees none of them and cannot change them.
        let (_, _, bobs) = call(&app, "GET", "/api/searches", Some(&bob_cookie), None).await;
        assert_eq!(bobs, json!([]));
        let path = format!("/api/searches/{id}");
        let rename = json!({ "name": "Mine now", "query": "from:anna" });
        let (status, _, _) = call(&app, "PUT", &path, Some(&bob_cookie), Some(rename.clone())).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _, _) = call(&app, "DELETE", &path, Some(&bob_cookie), None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        // The owner can rename and remove.
        let (status, _, _) = call(&app, "PUT", &path, Some(&cookie), Some(rename)).await;
        assert_eq!(status, StatusCode::OK);
        let (status, _, _) = call(&app, "DELETE", &path, Some(&cookie), None).await;
        assert_eq!(status, StatusCode::OK);
        let (_, _, list) = call(&app, "GET", "/api/searches", Some(&cookie), None).await;
        let names: Vec<&str> = list
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["Nobody", "words"]);
    }

    #[tokio::test]
    async fn important_and_delay_take_a_conversation_out_of_the_inbox() {
        let (app, state) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, cookie, _) = call(&app, "POST", "/api/register", None, Some(admin)).await;
        let cookie = cookie.unwrap();
        let bob = json!({ "email": "bob@example.org", "password": "password2" });
        call(&app, "POST", "/api/users", Some(&cookie), Some(bob.clone())).await;
        let (_, bob_cookie, _) = call(&app, "POST", "/api/login", None, Some(bob)).await;
        let bob_cookie = bob_cookie.unwrap();
        let (thread, message, sender) = seed_mail(&state, 1).await;
        let db = &state.db;
        sqlx::query("UPDATE senders SET category = 'important' WHERE id = ?")
            .bind(sender)
            .execute(db)
            .await
            .unwrap();

        // (inbox, important, delayed) list lengths
        let lists = async || -> (usize, usize, usize) {
            let mut lengths = Vec::new();
            for mailbox in ["important", "flagged", "delayed"] {
                let path = format!("/api/threads?box={mailbox}");
                let (_, _, body) = call(&app, "GET", &path, Some(&cookie), None).await;
                lengths.push(body.as_array().unwrap().len());
            }
            (lengths[0], lengths[1], lengths[2])
        };
        let act = async |who: &str, body: Value| call(&app, "POST", "/api/mail/actions", Some(who), Some(body)).await;
        let counts = async || call(&app, "GET", "/api/counts", Some(&cookie), None).await.2;
        assert_eq!(lists().await, (1, 0, 0));

        // Another user cannot move it.
        let (_, _, body) = act(&bob_cookie, json!({ "action": "important", "thread_ids": [thread] })).await;
        assert_eq!(body["affected"], 0);
        let (_, _, body) = act(
            &bob_cookie,
            json!({ "action": "delay", "thread_ids": [thread], "days": 1 }),
        )
        .await;
        assert_eq!(body["affected"], 0);
        assert_eq!(lists().await, (1, 0, 0));

        // Important: leaves the inbox, and the unread count goes with it.
        act(&cookie, json!({ "action": "important", "thread_ids": [thread] })).await;
        assert_eq!(lists().await, (0, 1, 0));
        let c = counts().await;
        assert_eq!(
            (c["unread_important"].as_i64(), c["unread_flagged"].as_i64()),
            (Some(0), Some(1))
        );
        let (_, _, detail) = call(&app, "GET", &format!("/api/threads/{thread}"), Some(&cookie), None).await;
        assert_eq!(detail["important"], true);
        let (_, _, page) = call(&app, "GET", "/api/feed?box=flagged", Some(&cookie), None).await;
        assert_eq!(page.as_array().unwrap().len(), 1);
        // And back, here by single mail as from a search result.
        act(&cookie, json!({ "action": "unimportant", "message_ids": [message] })).await;
        assert_eq!(lists().await, (1, 0, 0));

        // Delay: only the offered numbers of days.
        let (status, _, _) = act(&cookie, json!({ "action": "delay", "thread_ids": [thread], "days": 5 })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (status, _, _) = act(&cookie, json!({ "action": "delay", "thread_ids": [thread] })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        act(&cookie, json!({ "action": "read", "thread_ids": [thread] })).await;
        act(&cookie, json!({ "action": "delay", "thread_ids": [thread], "days": 2 })).await;
        assert_eq!(lists().await, (0, 0, 1));
        assert_eq!(counts().await["delayed"], 1);
        let until: i64 = sqlx::query_scalar("SELECT snoozed_until FROM threads WHERE id = ?")
            .bind(thread)
            .fetch_one(db)
            .await
            .unwrap();
        let ahead = until - crate::state::now();
        assert!(ahead > 86_400 && ahead <= 3 * 86_400, "returns in {ahead} s");
        let (_, _, detail) = call(&app, "GET", &format!("/api/threads/{thread}"), Some(&cookie), None).await;
        assert_eq!(detail["snoozed_until"], until);

        // Brought back early: in the inbox again, still read.
        act(&cookie, json!({ "action": "undelay", "thread_ids": [thread] })).await;
        assert_eq!(lists().await, (1, 0, 0));
        assert_eq!(counts().await["unread_important"], 0);

        // The delay runs out: back in the inbox, unread, marked as returned.
        act(&cookie, json!({ "action": "delay", "thread_ids": [thread], "days": 1 })).await;
        assert_eq!(crate::mail::delay::wake_due(&state).await.unwrap(), 0, "not due yet");
        sqlx::query("UPDATE threads SET snoozed_until = ? WHERE id = ?")
            .bind(crate::state::now() - 5)
            .bind(thread)
            .execute(db)
            .await
            .unwrap();
        assert_eq!(crate::mail::delay::wake_due(&state).await.unwrap(), 1);
        assert_eq!(lists().await, (1, 0, 0));
        assert_eq!(counts().await["unread_important"], 1);
        let (snoozed, returned): (Option<i64>, Option<i64>) =
            sqlx::query_as("SELECT snoozed_until, returned_at FROM threads WHERE id = ?")
                .bind(thread)
                .fetch_one(db)
                .await
                .unwrap();
        assert!(snoozed.is_none() && returned.is_some());
        assert_eq!(
            crate::mail::delay::wake_due(&state).await.unwrap(),
            0,
            "returned only once"
        );
    }

    #[tokio::test]
    async fn sender_pictures_come_from_the_cache_and_only_for_known_senders() {
        let (app, state) = test_app_with(true).await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, cookie, _) = call(&app, "POST", "/api/register", None, Some(admin)).await;
        let cookie = cookie.unwrap();
        // A sender anna@example.com the user has mail from.
        seed_mail(&state, 1).await;
        let db = &state.db;
        let cache = async |key: &str, mime: Option<&str>, data: Option<&[u8]>| {
            sqlx::query("INSERT OR REPLACE INTO avatar_cache (key, mime, data, fetched_at) VALUES (?, ?, ?, ?)")
                .bind(key)
                .bind(mime)
                .bind(data)
                .bind(crate::state::now())
                .execute(db)
                .await
                .unwrap();
        };
        // Status, content type, whether the sandboxing policy is set, body.
        let get = async |address: &str, who: Option<&str>| {
            let mut request = Request::builder().uri(format!("/api/avatar?address={address}"));
            if let Some(cookie) = who {
                request = request.header(header::COOKIE, cookie);
            }
            let response = app
                .router
                .clone()
                .oneshot(request.body(Body::empty()).unwrap())
                .await
                .unwrap();
            let status = response.status();
            let header_text = |name: header::HeaderName| {
                response
                    .headers()
                    .get(name)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or_default()
                    .to_string()
            };
            let content_type = header_text(header::CONTENT_TYPE);
            let sandboxed = header_text(header::CONTENT_SECURITY_POLICY).contains("sandbox");
            let body = response.into_body().collect().await.unwrap().to_bytes().to_vec();
            (status, content_type, sandboxed, body)
        };

        // Nothing found at either source (both cached as missing): initials are used.
        cache("g:anna@example.com", None, None).await;
        cache("b:example.com", None, None).await;
        assert_eq!(get("anna@example.com", Some(&cookie)).await.0, StatusCode::NOT_FOUND);

        // The domain's BIMI logo: served as SVG, sandboxed.
        let logo = br#"<svg xmlns="http://www.w3.org/2000/svg"><circle r="4"/></svg>"#;
        cache("b:example.com", Some("image/svg+xml"), Some(logo)).await;
        let (status, content_type, sandboxed, body) = get("Anna@Example.com", Some(&cookie)).await;
        assert_eq!(
            (status, content_type.as_str(), sandboxed),
            (StatusCode::OK, "image/svg+xml", true)
        );
        assert_eq!(body, logo);

        // The person's own Gravatar wins over the domain's logo.
        cache("g:anna@example.com", Some("image/png"), Some(b"png-bytes")).await;
        let (status, content_type, _, body) = get("anna@example.com", Some(&cookie)).await;
        assert_eq!(
            (status, content_type.as_str(), body.as_slice()),
            (StatusCode::OK, "image/png", &b"png-bytes"[..])
        );

        // An address the user has no mail from is not looked up, cached or not.
        cache("g:stranger@example.com", Some("image/png"), Some(b"x")).await;
        assert_eq!(
            get("stranger@example.com", Some(&cookie)).await.0,
            StatusCode::NOT_FOUND
        );
        // Not without logging in.
        assert_eq!(get("anna@example.com", None).await.0, StatusCode::UNAUTHORIZED);

        // Switched off: no pictures at all.
        let (app_off, state_off) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, cookie_off, _) = call(&app_off, "POST", "/api/register", None, Some(admin)).await;
        seed_mail(&state_off, 1).await;
        sqlx::query("INSERT INTO avatar_cache (key, mime, data, fetched_at) VALUES ('g:anna@example.com', 'image/png', x'00', ?)")
            .bind(crate::state::now())
            .execute(&state_off.db)
            .await
            .unwrap();
        let request = Request::builder()
            .uri("/api/avatar?address=anna@example.com")
            .header(header::COOKIE, cookie_off.unwrap())
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            app_off.router.oneshot(request).await.unwrap().status(),
            StatusCode::NOT_FOUND
        );
    }

    #[tokio::test]
    async fn automatic_archive_takes_only_old_seen_inbox_conversations() {
        let (app, state) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, cookie, _) = call(&app, "POST", "/api/register", None, Some(admin)).await;
        let cookie = cookie.unwrap();
        // Account 1 with inbox folder 1, sender anna, and one very old unread mail.
        let (_, _, anna) = seed_mail(&state, 1).await;
        let db = &state.db;
        // Server moves stay pending: the mail server accepts the connection and says nothing.
        let silent = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        sqlx::query(
            "UPDATE accounts SET archive_folder = 'Archive', imap_host = '127.0.0.1', imap_port = ?, password_enc = ?",
        )
        .bind(silent.local_addr().unwrap().port())
        .bind(crypto::encrypt(&state.config.master_key, "secret").unwrap())
        .execute(db)
        .await
        .unwrap();
        sqlx::query("UPDATE senders SET category = 'important' WHERE id = ?")
            .bind(anna)
            .execute(db)
            .await
            .unwrap();
        let news: i64 = sqlx::query_scalar(
            "INSERT INTO senders (user_id, address, category) VALUES (1, 'news@example.com', 'feed') RETURNING id",
        )
        .fetch_one(db)
        .await
        .unwrap();

        let week = 7 * 24 * 3600;
        let now = crate::state::now();
        // (subject, sender, age in weeks, seen, flagged, delayed)
        let mails = [
            ("old seen", anna, 10, true, false, false),
            ("old unseen", anna, 10, false, false, false),
            ("old important", anna, 10, true, true, false),
            ("old delayed", anna, 10, true, false, true),
            ("recent seen", anna, 1, true, false, false),
            ("old newsletter", news, 10, true, false, false),
        ];
        for (uid, (subject, sender, weeks, seen, flagged, delayed)) in mails.iter().enumerate() {
            let thread: i64 = sqlx::query_scalar(
                "INSERT INTO threads (user_id, subject, sender_id, snoozed_until) VALUES (1, ?, ?, ?) RETURNING id",
            )
            .bind(subject)
            .bind(sender)
            .bind(delayed.then_some(now + week))
            .fetch_one(db)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO messages (user_id, account_id, folder_id, uid, thread_id, sender_id, message_id,
                     from_addr, subject, date, seen, flagged)
                 VALUES (1, 1, 1, ?, ?, ?, ?, 'x@example.com', ?, ?, ?, ?)",
            )
            .bind(100 + uid as i64)
            .bind(thread)
            .bind(sender)
            .bind(format!("auto{uid}@example.com"))
            .bind(subject)
            .bind(now - weeks * week)
            .bind(seen)
            .bind(flagged)
            .execute(db)
            .await
            .unwrap();
        }
        let archived = async || -> Vec<String> {
            sqlx::query_scalar(
                "SELECT m.subject FROM messages m JOIN folders f ON f.id = m.folder_id
                 WHERE f.role = 'archive' ORDER BY m.subject",
            )
            .fetch_all(db)
            .await
            .unwrap()
        };
        let preview = async |weeks: i64| {
            let path = format!("/api/settings/auto-archive/preview?weeks={weeks}");
            call(&app, "GET", &path, Some(&cookie), None).await
        };

        // Off by default, and the preview says what a setting would do without doing it.
        let (_, _, settings) = call(&app, "GET", "/api/settings", Some(&cookie), None).await;
        assert_eq!(settings["auto_archive_weeks"], 0);
        assert_eq!(preview(4).await.2["count"], 1);
        assert_eq!(preview(20).await.2["count"], 0, "nothing seen is that old");
        assert_eq!(preview(0).await.2["count"], 0);
        assert_eq!(preview(-1).await.0, StatusCode::BAD_REQUEST);
        assert_eq!(preview(600).await.0, StatusCode::BAD_REQUEST);
        assert!(archived().await.is_empty());

        // Turning it on archives what is due at once: only the old, seen Inbox conversation.
        let (status, _, body) = call(
            &app,
            "PUT",
            "/api/settings/auto-archive",
            Some(&cookie),
            Some(json!({ "weeks": 4 })),
        )
        .await;
        assert_eq!((status, body["archived"].as_i64()), (StatusCode::OK, Some(1)));
        assert_eq!(archived().await, ["old seen"]);
        let (_, _, settings) = call(&app, "GET", "/api/settings", Some(&cookie), None).await;
        assert_eq!(settings["auto_archive_weeks"], 4);
        assert_eq!(preview(4).await.2["count"], 0, "nothing left to do");

        // A later run takes what has become due since: the recent mail, once it is old enough.
        sqlx::query("UPDATE messages SET date = ? WHERE subject = 'recent seen'")
            .bind(now - 5 * week)
            .execute(db)
            .await
            .unwrap();
        assert_eq!(crate::api::autoarchive::run_for_user(&state, 1, 4).await.unwrap(), 1);
        assert_eq!(archived().await, ["old seen", "recent seen"]);

        // Off again: nothing more is archived, whatever its age.
        let (status, _, body) = call(
            &app,
            "PUT",
            "/api/settings/auto-archive",
            Some(&cookie),
            Some(json!({ "weeks": 0 })),
        )
        .await;
        assert_eq!((status, body["archived"].as_i64()), (StatusCode::OK, Some(0)));
        sqlx::query("UPDATE messages SET seen = 1 WHERE subject = 'old unseen'")
            .execute(db)
            .await
            .unwrap();
        assert_eq!(crate::api::autoarchive::run_for_user(&state, 1, 0).await.unwrap(), 0);
        assert_eq!(archived().await, ["old seen", "recent seen"]);
    }

    #[tokio::test]
    async fn classifying_moves_threads_between_views() {
        let (app, state) = test_app().await;
        let admin = json!({ "email": "admin@example.org", "password": "password1" });
        let (_, cookie, _) = call(&app, "POST", "/api/register", None, Some(admin)).await;
        let cookie = cookie.unwrap();
        let (_, _, sender) = seed_mail(&state, 1).await;
        let count = |body: Value| body.as_array().unwrap().len();
        let path = format!("/api/senders/{sender}/category");

        let (_, _, important) = call(&app, "GET", "/api/threads?box=important", Some(&cookie), None).await;
        assert_eq!(count(important), 0, "unscreened mail stays out of Important");

        call(
            &app,
            "POST",
            &path,
            Some(&cookie),
            Some(json!({ "category": "important" })),
        )
        .await;
        let (_, _, important) = call(&app, "GET", "/api/threads?box=important", Some(&cookie), None).await;
        let (_, _, screener) = call(&app, "GET", "/api/screener", Some(&cookie), None).await;
        assert_eq!((count(important), count(screener)), (1, 0));

        call(&app, "POST", &path, Some(&cookie), Some(json!({ "category": "feed" }))).await;
        let (_, _, important) = call(&app, "GET", "/api/threads?box=important", Some(&cookie), None).await;
        let (_, _, feed) = call(&app, "GET", "/api/feed", Some(&cookie), None).await;
        assert_eq!((count(important), count(feed)), (0, 1));
        // Nice to know is a conversation list as well, and each list can be read on one page.
        let (_, _, feed_list) = call(&app, "GET", "/api/threads?box=feed", Some(&cookie), None).await;
        assert_eq!(count(feed_list), 1);
        for (mailbox, expected) in [("feed", 1), ("important", 0), ("junk", 0), ("sent", 0)] {
            let path = format!("/api/feed?box={mailbox}");
            let (status, _, page) = call(&app, "GET", &path, Some(&cookie), None).await;
            assert_eq!((status, count(page)), (StatusCode::OK, expected), "{mailbox}");
        }
        let (status, _, _) = call(&app, "GET", "/api/feed?box=bogus", Some(&cookie), None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);

        let (status, _, _) = call(&app, "POST", &path, Some(&cookie), Some(json!({ "category": "bogus" }))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
}
