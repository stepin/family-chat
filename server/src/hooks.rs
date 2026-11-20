//! Incoming webhooks: a program sends `POST <family>/hooks/<token>` and the
//! text appears in one group, the way Slack's incoming webhooks work.
//!
//! Chats are end-to-end encrypted, so the server cannot write into a group
//! by itself. A webhook is therefore a member of the family with an identity
//! of its own whose key the server holds (an MCP connection of the kind
//! `Mode::Hook`, stored next to the others in `mcp/`). The owner of the group
//! creates it here and adds it to the group in the app, like any member; from
//! then on the server can read that group too (docs/SECURITY-MODEL.md). The
//! address is the secret: its last part is a token shown once.

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Json;
use axum::body::Body;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::api::{Auth, ClientIp, read_body, read_json};
use crate::app::{ApiError, AppState};
use crate::client::IdentityKeys;
use crate::client::payload::MAX_BODY_BYTES;
use crate::datadir::now_ms;
use crate::error::io_error;
use crate::ids::{ChatId, DevId, b64_encode};
use crate::mcp::conn::{self, Conn, ConnFile, Level, MAX_CONNECTIONS, Mode};
use crate::mcp::manage::{identity_active, label, register_helper};
use crate::mcp::tools::{self, Ctx, ToolError};
use crate::store::{Caller, Chat, ChatKind};
use crate::webpush::random_bytes;

/// Webhooks of one group.
pub const MAX_HOOKS_PER_CHAT: usize = 10;
/// Largest request a webhook address takes.
pub const MAX_REQUEST_BYTES: usize = 64 * 1024;
/// Messages one webhook may send per minute.
pub const MAX_PER_MINUTE: usize = 60;
const WINDOW: Duration = Duration::from_secs(60);

/// How often each webhook wrote lately (memory only).
#[derive(Default)]
pub struct Rate {
    sent: Mutex<HashMap<String, VecDeque<Instant>>>,
}

impl Rate {
    /// Counts one message of a webhook, or says how many seconds to wait.
    fn take(&self, id: &str, now: Instant) -> Result<(), u64> {
        let mut map = self.sent.lock().unwrap_or_else(|e| e.into_inner());
        let q = map.entry(id.to_string()).or_default();
        while q.front().is_some_and(|t| now.duration_since(*t) >= WINDOW) {
            q.pop_front();
        }
        if q.len() >= MAX_PER_MINUTE {
            return Err(WINDOW.saturating_sub(now.duration_since(q[0])).as_secs().max(1));
        }
        q.push_back(now);
        Ok(())
    }

    fn forget(&self, id: &str) {
        self.sent.lock().unwrap_or_else(|e| e.into_inner()).remove(id);
    }
}

fn enabled(st: &AppState) -> Result<(), ApiError> {
    if st.settings.webhooks {
        Ok(())
    } else {
        Err(ApiError::not_found(
            "webhooks_disabled",
            "webhooks are switched off on this server",
        ))
    }
}

fn hooks(st: &AppState) -> Vec<Arc<Conn>> {
    let mut list = st.mcp.list();
    list.retain(|c| c.file.mode == Mode::Hook);
    list
}

fn chat_of(st: &AppState, conn: &Conn) -> Option<Chat> {
    let id = conn.file.chat?;
    st.store.read(|m| m.chats.get(&id).cloned())
}

/// Who gives a webhook a new address or deletes it: the owner of its group, and whoever created it.
fn may_manage(conn: &Conn, chat: Option<&Chat>, c: &Caller) -> bool {
    conn.file.created_by == c.user || chat.is_some_and(|g| g.owner == Some(c.user))
}

fn hook_json(st: &AppState, conn: &Conn, c: &Caller) -> Value {
    let f = &conn.file;
    let chat = chat_of(st, conn);
    json!({
        "id": f.id,
        "name": f.name,
        "chat": f.chat,
        "userId": f.user_id,
        "createdBy": f.created_by,
        "createdAt": f.created_at,
        "active": identity_active(st, conn),
        // The owner of the group added the webhook's identity to it (and did not remove it since).
        "inGroup": chat.as_ref().is_some_and(|g| g.is_member(&f.user_id)),
        "mine": may_manage(conn, chat.as_ref(), c),
    })
}

fn find(st: &AppState, id: &str) -> Result<Arc<Conn>, ApiError> {
    st.mcp
        .get(id)
        .filter(|c| c.file.mode == Mode::Hook)
        .ok_or_else(|| ApiError::not_found("not_found", "no such webhook"))
}

#[derive(Deserialize)]
pub struct ListQuery {
    chat: Option<String>,
}

/// `GET /v1/hooks[?chat=<id>]`: the webhooks of the groups the caller is in
/// (an administrator sees all of the family).
pub async fn list(
    State(st): State<Arc<AppState>>,
    Auth(c): Auth,
    Query(q): Query<ListQuery>,
) -> Result<Response, ApiError> {
    enabled(&st)?;
    let only = match q.chat.as_deref() {
        None => None,
        Some(s) => Some(ChatId::parse(s).ok_or_else(|| ApiError::bad_request("chat must be a chat id"))?),
    };
    let list: Vec<Value> = hooks(&st)
        .iter()
        .filter(|h| only.is_none() || h.file.chat == only)
        .filter(|h| c.admin || h.file.created_by == c.user || chat_of(&st, h).is_some_and(|g| g.is_member(&c.user)))
        .map(|h| hook_json(&st, h, &c))
        .collect();
    Ok(Json(json!({ "hooks": list })).into_response())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateBody {
    /// The group the webhook writes into; the caller owns it.
    chat: ChatId,
    /// The name its messages are signed with.
    name: String,
}

/// `POST /v1/hooks`: a new webhook for a group of the caller. The answer has
/// its token (the last part of its address), shown once. The webhook can
/// write after the caller's app has added `userId` to the group.
pub async fn create(
    State(st): State<Arc<AppState>>,
    Auth(c): Auth,
    headers: HeaderMap,
    body: Body,
) -> Result<Response, ApiError> {
    enabled(&st)?;
    let b: CreateBody = read_json(&headers, body).await?;
    let name = label(&b.name)?;
    let chat = st
        .store
        .read(|m| m.chats.get(&b.chat).cloned())
        .filter(|g| g.kind == ChatKind::Group && g.is_member(&c.user))
        .ok_or_else(|| ApiError::not_found("chat_not_found", "no such group"))?;
    if chat.owner != Some(c.user) {
        return Err(ApiError::forbidden(
            "not_owner",
            "only the owner of the group creates a webhook for it",
        ));
    }
    if st.mcp.len() >= MAX_CONNECTIONS {
        return Err(ApiError::conflict(
            "too_many",
            "too many webhooks and AI assistants in this family",
        ));
    }
    if hooks(&st).iter().filter(|h| h.file.chat == Some(chat.id)).count() >= MAX_HOOKS_PER_CHAT {
        return Err(ApiError::conflict("too_many", "too many webhooks in this group"));
    }
    let now = now_ms();
    let seed = random_bytes::<32>();
    let keys = IdentityKeys::from_seed(&seed);
    let dev = DevId(random_bytes::<10>());
    let (token, token_hash) = conn::new_hook_token();
    let file = ConnFile {
        id: conn::new_id(),
        name: name.clone(),
        mode: Mode::Hook,
        user_id: keys.user_id,
        dev_id: dev,
        seed: b64_encode(&seed),
        token_hash,
        // Sending is all a webhook does; the level also lets the server keep its numbering in order.
        levels: vec![Level::Write],
        created_by: c.user,
        created_at: now,
        chat: Some(chat.id),
        seq: Default::default(),
        hidden: Default::default(),
    };
    // On disk before the family learns about the member, as for a helper: no member whose key nobody holds.
    let conn = st.mcp.insert(file).map_err(|e| io_error("write the webhook", e))?;
    if let Err(e) = register_helper(&st, &c, &keys, &name, None, dev, now).await {
        let _ = st.mcp.remove(&conn.file.id);
        return Err(e);
    }
    tracing::info!(
        "{}",
        tr!(
            "участник {} создал вебхук {} для группы {}",
            "member {} created the webhook {} for the group {}",
            c.user,
            conn.file.id,
            chat.id
        )
    );
    Ok((
        StatusCode::CREATED,
        Json(json!({ "hook": hook_json(&st, &conn, &c), "token": token })),
    )
        .into_response())
}

/// `POST /v1/hooks/<id>/token`: a new address; the old one stops working at once.
pub async fn rotate(
    State(st): State<Arc<AppState>>,
    Auth(c): Auth,
    UrlPath(id): UrlPath<String>,
) -> Result<Response, ApiError> {
    enabled(&st)?;
    let conn = find(&st, &id)?;
    if !may_manage(&conn, chat_of(&st, &conn).as_ref(), &c) {
        return Err(ApiError::forbidden(
            "not_allowed",
            "this webhook is managed by the owner of its group",
        ));
    }
    let (token, hash) = conn::new_hook_token();
    st.mcp
        .update(&id, |f| f.token_hash = hash)
        .map_err(|e| io_error("write the webhook", e))?
        .ok_or_else(|| ApiError::not_found("not_found", "no such webhook"))?;
    Ok(Json(json!({ "token": token })).into_response())
}

/// `DELETE /v1/hooks/<id>`: the address stops working, the key is deleted
/// from the server and the webhook's identity leaves the family (the owner's
/// app then takes it out of the group). An administrator may delete any.
pub async fn remove(
    State(st): State<Arc<AppState>>,
    Auth(c): Auth,
    UrlPath(id): UrlPath<String>,
) -> Result<Response, ApiError> {
    enabled(&st)?;
    let conn = find(&st, &id)?;
    if !(c.admin || may_manage(&conn, chat_of(&st, &conn).as_ref(), &c)) {
        return Err(ApiError::forbidden(
            "not_allowed",
            "this webhook is managed by the owner of its group",
        ));
    }
    st.mcp.remove(&id).map_err(|e| io_error("delete the webhook", e))?;
    st.mcp_views.forget(&id);
    st.hook_rate.forget(&id);
    let user = conn.file.user_id;
    if let Err(e) = st.store.write(move |w| w.remove_user(&user, now_ms())).await {
        tracing::warn!(
            "{}",
            tr!(
                "вебхук {id} удалён, но участник {user} не исключён: {}",
                "the webhook {id} is deleted, but member {user} was not removed: {}",
                e.message
            )
        );
    }
    tracing::info!(
        "{}",
        tr!(
            "участник {} удалил вебхук {id}",
            "member {} deleted the webhook {id}",
            c.user
        )
    );
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// Other methods at a webhook address.
pub async fn not_allowed() -> Response {
    let mut res = ApiError::new(
        StatusCode::METHOD_NOT_ALLOWED,
        "method_not_allowed",
        "a webhook address takes POST only",
    )
    .into_response();
    res.headers_mut()
        .insert(header::ALLOW, HeaderValue::from_static("POST"));
    res
}

/// `POST /hooks/<token>`: the text of the request becomes a message of the webhook in its group.
pub async fn incoming(
    State(st): State<Arc<AppState>>,
    ClientIp(ip): ClientIp,
    UrlPath(token): UrlPath<String>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    match deliver(&st, ip, &token, &headers, body).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn deliver(
    st: &Arc<AppState>,
    ip: IpAddr,
    token: &str,
    headers: &HeaderMap,
    body: Body,
) -> Result<Value, ApiError> {
    enabled(st)?;
    st.limiter.check(ip)?;
    let Some(conn) = st.mcp.by_hook_token(token) else {
        st.limiter.fail(ip);
        tracing::info!(
            "{}",
            tr!(
                "неизвестный адрес вебхука с адреса {ip}",
                "unknown webhook address from {ip}"
            )
        );
        return Err(ApiError::not_found(
            "unknown_hook",
            "no such webhook: the address is wrong, was replaced, or the webhook was deleted",
        ));
    };
    if !identity_active(st, &conn) {
        return Err(ApiError::new(
            StatusCode::GONE,
            "hook_gone",
            "the identity of this webhook was removed from the family",
        ));
    }
    let Some(chat) = conn.file.chat else {
        return Err(ApiError::internal("the webhook has no group"));
    };
    let bytes = read_body(headers, body, MAX_REQUEST_BYTES).await?;
    let text = clip(text_of(headers, &bytes)?);
    if let Err(wait) = st.hook_rate.take(&conn.file.id, Instant::now()) {
        let mut e = ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "rate_limited",
            format!("a webhook sends at most {MAX_PER_MINUTE} messages a minute"),
        );
        e.retry_after = Some(wait);
        return Err(e);
    }
    let ctx = Ctx {
        st: st.clone(),
        conn: conn.clone(),
        base: None,
    };
    let mut args = Map::new();
    args.insert("chat".into(), json!(chat));
    args.insert("text".into(), json!(text));
    let sent = tools::call(&ctx, "message_send", &args)
        .await
        .unwrap_or_else(|| Err(ToolError::new("internal", "message_send is gone")));
    // Which webhook wrote and how it went, never what: the text is a message of the family.
    tracing::info!(
        "{}",
        tr!(
            "вебхук {} написал в группу {chat}: {}",
            "the webhook {} wrote into the group {chat}: {}",
            conn.file.id,
            match &sent {
                Ok(_) => "ok",
                Err(e) => e.code,
            }
        )
    );
    match sent {
        Ok(v) => Ok(json!({ "ok": true, "id": v["id"], "time": v["time"] })),
        Err(e) => Err(send_error(e)),
    }
}

/// Why a message of a webhook was not stored, as an HTTP answer.
fn send_error(e: ToolError) -> ApiError {
    match e.code {
        // The owner's app has not added the webhook's identity to the group yet, or took it out.
        "chat_not_found" | "not_member" | "need_key" => ApiError::conflict(
            "not_in_group",
            "the webhook is not in its group: the owner of the group adds it in the app (group info, Webhooks)",
        ),
        "group_broken" => ApiError::conflict("group_broken", e.message),
        "invalid_argument" | "malformed" => ApiError::bad_request(e.message),
        "storage_full" => ApiError::storage_full(),
        code => ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, code, e.message),
    }
}

/// A message body holds at most `MAX_BODY_BYTES`: a longer text is cut at a character and ends with `…`.
fn clip(text: String) -> String {
    if text.len() <= MAX_BODY_BYTES {
        return text;
    }
    let mut end = MAX_BODY_BYTES - '…'.len_utf8();
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}

fn media_type(headers: &HeaderMap) -> String {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

/// The text a request carries. JSON the way Slack's incoming webhooks take it
/// (`{"text": "…"}`, also inside a form's `payload` field), or the body
/// itself as plain text. `curl -d` labels everything a form, so the body
/// decides: an object is JSON, anything else is the text.
fn text_of(headers: &HeaderMap, bytes: &[u8]) -> Result<String, ApiError> {
    let no_text =
        || ApiError::bad_request("no text: send JSON {\"text\": \"…\"} or the text itself as the body").code("no_text");
    let body = std::str::from_utf8(bytes).map_err(|_| ApiError::bad_request("the body must be UTF-8 text"))?;
    let ct = media_type(headers);
    let form_payload = (ct == "application/x-www-form-urlencoded")
        .then(|| body.trim().strip_prefix("payload="))
        .flatten()
        .map(|v| form_decode(v.split('&').next().unwrap_or("")));
    let (candidate, must_be_json) = match &form_payload {
        Some(p) => (p.as_str(), true),
        None => (body, ct == "application/json" || ct.ends_with("+json")),
    };
    let trimmed = candidate.trim();
    if trimmed.starts_with('{') || must_be_json {
        match serde_json::from_str::<Value>(trimmed) {
            Ok(Value::Object(o)) => {
                let text = slack_text(&o);
                return if text.trim().is_empty() {
                    Err(no_text())
                } else {
                    Ok(text)
                };
            }
            Ok(_) if must_be_json => {
                return Err(ApiError::bad_request("the JSON body must be an object with \"text\""));
            }
            Err(e) if must_be_json => return Err(ApiError::bad_request(format!("bad JSON body: {e}"))),
            // Text that only looks like JSON is still text.
            _ => {}
        }
    }
    if trimmed.is_empty() {
        return Err(no_text());
    }
    Ok(trimmed.to_string())
}

/// Percent-decoding of a form value (`+` is a space); bytes that do not decode stay as they are.
fn form_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                match std::str::from_utf8(&b[i + 1..i + 3])
                    .ok()
                    .and_then(|h| u8::from_str_radix(h, 16).ok())
                {
                    Some(byte) => {
                        out.push(byte);
                        i += 2;
                    }
                    None => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn str_of<'a>(o: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    o.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// The readable text of a Slack-style message: `text`, then what its
/// `blocks` and `attachments` say. Formatting, colours, buttons and the
/// `username`, `channel` and icon overrides are ignored: programs that
/// already speak to Slack can be pointed here unchanged.
fn slack_text(o: &Map<String, Value>) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut add = |s: &str| {
        if !lines.iter().any(|l| l == s) {
            lines.push(s.to_string());
        }
    };
    if let Some(t) = str_of(o, "text") {
        add(t);
    }
    let objects = |key: &str| -> Vec<&Map<String, Value>> {
        o.get(key)
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_object).collect())
            .unwrap_or_default()
    };
    for block in objects("blocks") {
        if let Some(t) = block
            .get("text")
            .and_then(Value::as_object)
            .and_then(|t| str_of(t, "text"))
        {
            add(t);
        }
        for f in block.get("fields").and_then(Value::as_array).into_iter().flatten() {
            if let Some(t) = f.as_object().and_then(|f| str_of(f, "text")) {
                add(t);
            }
        }
    }
    for a in objects("attachments") {
        let mut said = false;
        for key in ["pretext", "title", "text"] {
            if let Some(t) = str_of(a, key) {
                add(t);
                said = true;
            }
        }
        for f in a.get("fields").and_then(Value::as_array).into_iter().flatten() {
            let Some(f) = f.as_object() else { continue };
            match (str_of(f, "title"), str_of(f, "value")) {
                (Some(t), Some(v)) => add(&format!("{t}: {v}")),
                (None, Some(v)) => add(v),
                _ => continue,
            }
            said = true;
        }
        // `fallback` repeats the rest in one line: only when there is nothing else.
        if !said && let Some(t) = str_of(a, "fallback") {
            add(t);
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(ct: &'static str) -> HeaderMap {
        let mut h = HeaderMap::new();
        if !ct.is_empty() {
            h.insert(header::CONTENT_TYPE, HeaderValue::from_static(ct));
        }
        h
    }

    fn text(ct: &'static str, body: &str) -> Result<String, &'static str> {
        text_of(&headers(ct), body.as_bytes()).map_err(|e| e.code)
    }

    #[test]
    fn json_text_whatever_the_request_calls_itself() {
        for ct in [
            "application/json",
            "application/json; charset=utf-8",
            "application/x-www-form-urlencoded",
            "",
        ] {
            assert_eq!(text(ct, r#"{"text": " Привет "}"#).as_deref(), Ok("Привет"), "{ct}");
        }
        assert_eq!(
            text("application/json", r#"{"text": "", "username": "x"}"#),
            Err("no_text")
        );
        assert_eq!(text("application/json", "[1]"), Err("bad_request"));
        assert_eq!(text("application/json", "{oops"), Err("bad_request"));
    }

    #[test]
    fn plain_text_is_the_message() {
        assert_eq!(
            text("text/plain", "Сборка упала\nсм. журнал\n").as_deref(),
            Ok("Сборка упала\nсм. журнал")
        );
        // `curl -d` calls everything a form.
        assert_eq!(
            text("application/x-www-form-urlencoded", "disk=91%").as_deref(),
            Ok("disk=91%")
        );
        // Not JSON after all: still a message.
        assert_eq!(text("text/plain", "{не JSON}").as_deref(), Ok("{не JSON}"));
        assert_eq!(text("text/plain", "  \n"), Err("no_text"));
        assert_eq!(
            text_of(&headers(""), &[0xff, 0xfe]).map_err(|e| e.code),
            Err("bad_request")
        );
    }

    #[test]
    fn slack_form_payload() {
        let body = "payload=%7B%22text%22%3A%22%D0%9F%D1%80%D0%B8%D0%B2%D0%B5%D1%82+%D0%B2%D1%81%D0%B5%D0%BC%22%7D";
        assert_eq!(
            text("application/x-www-form-urlencoded", body).as_deref(),
            Ok("Привет всем")
        );
        assert_eq!(
            text("application/x-www-form-urlencoded", "payload=oops"),
            Err("bad_request")
        );
        assert_eq!(form_decode("a%2"), "a%2");
        assert_eq!(form_decode("100%25+%zz"), "100% %zz");
    }

    #[test]
    fn slack_blocks_and_attachments_become_lines() {
        let body = json!({
            "text": "Тревога",
            "username": "grafana",
            "blocks": [
                { "type": "header", "text": { "type": "plain_text", "text": "Диск" } },
                { "type": "section", "fields": [{ "type": "mrkdwn", "text": "сервер: nas" }] },
                { "type": "divider" },
            ],
            "attachments": [
                { "title": "Диск", "text": "Свободно 3%", "fallback": "Диск: свободно 3%", "color": "#f00",
                  "fields": [{ "title": "Узел", "value": "nas", "short": true }, { "value": "без названия" }] },
                { "fallback": "только кратко" },
            ],
        });
        assert_eq!(
            text("application/json", &body.to_string()).as_deref(),
            Ok("Тревога\nДиск\nсервер: nas\nСвободно 3%\nУзел: nas\nбез названия\nтолько кратко")
        );
    }

    #[test]
    fn a_long_text_is_cut_at_a_character() {
        assert_eq!(clip("коротко".into()), "коротко");
        let long = "я".repeat(MAX_BODY_BYTES);
        let cut = clip(long);
        assert!(cut.len() <= MAX_BODY_BYTES && cut.ends_with('…'));
        assert!(cut.chars().rev().nth(1) == Some('я'));
    }

    #[test]
    fn sixty_messages_a_minute() {
        let rate = Rate::default();
        let t0 = Instant::now();
        for i in 0..MAX_PER_MINUTE {
            assert!(rate.take("a", t0).is_ok(), "{i}");
        }
        assert_eq!(rate.take("a", t0 + Duration::from_secs(1)), Err(59));
        assert!(rate.take("b", t0).is_ok());
        assert!(rate.take("a", t0 + WINDOW).is_ok());
        rate.forget("a");
        assert!(rate.take("a", t0).is_ok());
    }
}
