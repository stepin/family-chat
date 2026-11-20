//! Over HTTP: incoming webhooks. The owner of a group creates one, adds its
//! identity to the group, and a program writes into the group with a plain
//! request to the webhook's address.

mod common;

use common::person::{GroupSide, Person};
use common::*;
use fcd::client::group::{add_group_members, remove_group_members, system_rng};
use fcd::client::payload::Payload;
use fcd::config::Overrides;
use fcd::ids::UserId;
use serde_json::{Value, json};

struct Hook {
    id: String,
    token: String,
    user: UserId,
}

impl Hook {
    fn path(&self) -> String {
        format!("/hooks/{}", self.token)
    }
}

async fn create(srv: &TestServer, by: &Person, g: &GroupSide, name: &str) -> Res {
    let body = json!({ "chat": g.chat.to_string(), "name": name }).to_string();
    by.send(srv, "POST", "/v1/hooks", Some(&body)).await
}

/// Creates a webhook and adds its identity to the group without the earlier messages, as the app does.
async fn hook(srv: &TestServer, owner: &Person, g: GroupSide, name: &str) -> (Hook, GroupSide) {
    let res = create(srv, owner, &g, name).await;
    assert_eq!(res.status, 201, "{}", String::from_utf8_lossy(&res.body));
    let j = res.json();
    let h = Hook {
        id: j["hook"]["id"].as_str().unwrap().to_string(),
        token: j["token"].as_str().unwrap().to_string(),
        user: UserId::parse(j["hook"]["userId"].as_str().unwrap()).unwrap(),
    };
    let member = owner.member_of(srv, &h.user).await;
    let change = add_group_members(&g.state, &owner.keys, &g.secret, &[member], false, &mut system_rng).unwrap();
    let g = owner.change_group(srv, &g, change).await;
    (h, g)
}

async fn post(srv: &TestServer, path: &str, content_type: &str, body: &str) -> Res {
    request("POST", &srv.url(path), &[("Content-Type", content_type)], Some(body)).await
}

async fn post_json(srv: &TestServer, h: &Hook, body: Value) -> Res {
    post(srv, &h.path(), "application/json", &body.to_string()).await
}

fn code(res: &Res) -> String {
    res.json()["error"].as_str().unwrap_or("").to_string()
}

/// The texts `who` reads in the group after `after`, with who signed them.
async fn texts(srv: &TestServer, who: &Person, g: &GroupSide, after: u64) -> Vec<(UserId, String)> {
    who.read_group(srv, g, after)
        .await
        .into_iter()
        .filter_map(|s| match s.payload {
            Payload::Msg(m) => Some((s.sender, m.body.unwrap_or_default())),
            _ => None,
        })
        .collect()
}

async fn hooks_of(srv: &TestServer, who: &Person, g: &GroupSide) -> Vec<Value> {
    let res = who.send(srv, "GET", &format!("/v1/hooks?chat={}", g.chat), None).await;
    assert_eq!(res.status, 200, "{}", String::from_utf8_lossy(&res.body));
    res.json()["hooks"].as_array().unwrap().clone()
}

#[tokio::test]
async fn a_webhook_writes_into_its_group() {
    let tmp = tempfile::tempdir().unwrap();
    let srv = start(tmp.path(), Overrides::default()).await;
    let (mama, papa) = Person::family(&srv).await;
    let hello = get(&srv.url("/v1/hello")).await.json();
    assert_eq!(hello["webhooks"], true);

    // Papa is not an administrator: owning the group is enough.
    let g = papa.create_group(&srv, "Дом", &[mama.member()]).await;
    let (before, _) = papa.say_group(&srv, &g, "до вебхука").await;
    let res = create(&srv, &papa, &g, " Мониторинг ").await;
    assert_eq!(res.status, 201, "{}", String::from_utf8_lossy(&res.body));
    let j = res.json();
    let made = &j["hook"];
    assert_eq!(
        (made["name"].as_str(), made["chat"].as_str(), made["inGroup"].as_bool()),
        (Some("Мониторинг"), Some(g.chat.to_string().as_str()), Some(false))
    );
    assert_eq!(
        (made["mine"].as_bool(), made["active"].as_bool()),
        (Some(true), Some(true))
    );
    assert_eq!(made["createdBy"], papa.user.to_string().as_str());
    let h = Hook {
        id: made["id"].as_str().unwrap().to_string(),
        token: j["token"].as_str().unwrap().to_string(),
        user: UserId::parse(made["userId"].as_str().unwrap()).unwrap(),
    };
    assert!(h.token.starts_with("fch_") && h.token.len() > 40);

    // Its identity is a member of the family, marked for everyone to see.
    let users = mama.send(&srv, "GET", "/v1/users", None).await.json();
    let entry = users["users"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["userId"] == h.user.to_string().as_str())
        .expect("the webhook's identity is listed")
        .clone();
    assert_eq!(
        (entry["mcp"].as_str(), entry["removed"].as_bool()),
        (Some("hook"), Some(false))
    );

    // Until the owner adds it to the group there is nothing it can write with.
    let res = post_json(&srv, &h, json!({ "text": "рано" })).await;
    assert_eq!((res.status, code(&res).as_str()), (409, "not_in_group"));

    let member = papa.member_of(&srv, &h.user).await;
    let change = add_group_members(&g.state, &papa.keys, &g.secret, &[member], false, &mut system_rng).unwrap();
    let g = papa.change_group(&srv, &g, change).await;
    assert_eq!(hooks_of(&srv, &papa, &g).await[0]["inGroup"], true);

    // JSON the way Slack takes it.
    let res = post_json(
        &srv,
        &h,
        json!({ "text": "Диск заполнен на 91%", "username": "ignored" }),
    )
    .await;
    assert_eq!(res.status, 200, "{}", String::from_utf8_lossy(&res.body));
    let sent = res.json();
    assert_eq!(sent["ok"], true);
    assert!(sent["id"].as_u64().unwrap() > before && sent["time"].as_str().unwrap().ends_with('Z'));
    assert_eq!(res.header("cache-control"), Some("no-store"));
    assert!(res.header("access-control-allow-origin").is_none());
    // The text itself, and what `curl -d` sends without a content type of its own.
    let res = post(&srv, &h.path(), "text/plain; charset=utf-8", "Резервная копия готова\n").await;
    assert_eq!(res.status, 200, "{}", String::from_utf8_lossy(&res.body));
    let res = post(
        &srv,
        &h.path(),
        "application/x-www-form-urlencoded",
        r#"{"text":"из curl"}"#,
    )
    .await;
    assert_eq!(res.status, 200, "{}", String::from_utf8_lossy(&res.body));
    let res = post(
        &srv,
        &h.path(),
        "application/x-www-form-urlencoded",
        "payload=%7B%22text%22%3A%22form%22%7D",
    )
    .await;
    assert_eq!(res.status, 200, "{}", String::from_utf8_lossy(&res.body));

    // Mama's app reads them as messages signed by the webhook's identity; what was said before stays closed to it.
    let mama_side = mama.open_group(&srv, &g.chat).await;
    assert_eq!(
        texts(&srv, &mama, &mama_side, before).await,
        [
            (h.user, "Диск заполнен на 91%".to_string()),
            (h.user, "Резервная копия готова".to_string()),
            (h.user, "из curl".to_string()),
            (h.user, "form".to_string()),
        ]
    );

    // What does not carry a text.
    let res = post_json(&srv, &h, json!({ "text": "  " })).await;
    assert_eq!((res.status, code(&res).as_str()), (400, "no_text"));
    let res = post(&srv, &h.path(), "application/json", "{oops").await;
    assert_eq!(res.status, 400);
    let res = post(&srv, &h.path(), "text/plain", &"я".repeat(40_000)).await;
    assert_eq!((res.status, code(&res).as_str()), (413, "too_large"));
    // A text longer than a message holds is cut, not lost.
    let res = post(&srv, &h.path(), "text/plain", &"я".repeat(10_000)).await;
    assert_eq!(res.status, 200, "{}", String::from_utf8_lossy(&res.body));
    let last = texts(&srv, &mama, &mama_side, before).await.pop().unwrap().1;
    assert!(last.len() <= 16_384 && last.ends_with('…'), "{}", last.len());

    // Only POST, and the token is not an MCP token.
    let res = get(&srv.url(&h.path())).await;
    assert_eq!((res.status, res.header("allow")), (405, Some("POST")));
    let auth = format!("Bearer {}", h.token);
    let res = request(
        "POST",
        &srv.url("/mcp"),
        &[("Authorization", &auth), ("Content-Type", "application/json")],
        Some(r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#),
    )
    .await;
    assert_eq!(res.status, 401);

    // The app's screens for assistants do not show or change webhooks.
    let conns = mama.send(&srv, "GET", "/v1/mcp", None).await.json();
    assert_eq!(conns["connections"], json!([]));
    let res = mama.send(&srv, "DELETE", &format!("/v1/mcp/{}", h.id), None).await;
    assert_eq!(res.status, 404);
    let res = papa
        .send(
            &srv,
            "PUT",
            &format!("/v1/mcp/{}", h.id),
            Some(r#"{"levels":["read"]}"#),
        )
        .await;
    assert_eq!(res.status, 404);
    let res = mama
        .send(&srv, "POST", "/v1/mcp", Some(r#"{"mode":"hook","name":"x"}"#))
        .await;
    assert_eq!(res.status, 400);

    // A member of the group sees the webhook; the owner manages it.
    let seen = hooks_of(&srv, &mama, &g).await;
    assert_eq!((seen.len(), seen[0]["mine"].as_bool()), (1, Some(false)));
    assert!(seen[0].get("token").is_none() && seen[0].get("seed").is_none());
    let son = mama.invite(&srv, "Сын").await;
    assert!(hooks_of(&srv, &son, &g).await.is_empty());
    let token_path = format!("/v1/hooks/{}/token", h.id);
    assert_eq!(son.send(&srv, "POST", &token_path, None).await.status, 403);
    assert_eq!(mama.send(&srv, "POST", &token_path, None).await.status, 403);
    assert_eq!(
        son.send(&srv, "DELETE", &format!("/v1/hooks/{}", h.id), None)
            .await
            .status,
        403
    );

    // A new address: the old one stops at once.
    let res = papa.send(&srv, "POST", &token_path, None).await;
    assert_eq!(res.status, 200, "{}", String::from_utf8_lossy(&res.body));
    let fresh = Hook {
        id: h.id.clone(),
        token: res.json()["token"].as_str().unwrap().to_string(),
        user: h.user,
    };
    let res = post_json(&srv, &h, json!({ "text": "по старому адресу" })).await;
    assert_eq!((res.status, code(&res).as_str()), (404, "unknown_hook"));
    assert_eq!(
        post_json(&srv, &fresh, json!({ "text": "по новому" })).await.status,
        200
    );

    // It survives a restart: the key and the group are on disk.
    srv.stop().await;
    let srv = open(tmp.path(), Overrides::default()).await;
    assert_eq!(
        post_json(&srv, &fresh, json!({ "text": "после перезапуска" }))
            .await
            .status,
        200
    );
    let said = texts(&srv, &mama, &mama_side, before).await;
    assert_eq!(said.last().unwrap(), &(h.user, "после перезапуска".to_string()));

    // Taken out of the group by the owner: the address answers that it has nowhere to write.
    let out = remove_group_members(&g.state, &papa.keys, &[h.user], &mut system_rng).unwrap();
    let g = papa.change_group(&srv, &g, out).await;
    let res = post_json(&srv, &fresh, json!({ "text": "мимо" })).await;
    assert_eq!((res.status, code(&res).as_str()), (409, "not_in_group"));
    assert_eq!(hooks_of(&srv, &papa, &g).await[0]["inGroup"], false);

    // Deleted: the address is gone and the identity leaves the family.
    let res = papa.send(&srv, "DELETE", &format!("/v1/hooks/{}", h.id), None).await;
    assert_eq!(res.status, 204);
    let res = post_json(&srv, &fresh, json!({ "text": "никуда" })).await;
    assert_eq!((res.status, code(&res).as_str()), (404, "unknown_hook"));
    assert!(hooks_of(&srv, &papa, &g).await.is_empty());
    let users = mama.send(&srv, "GET", "/v1/users", None).await.json();
    let entry = users["users"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["userId"] == h.user.to_string().as_str())
        .unwrap()
        .clone();
    assert_eq!((entry["removed"].as_bool(), entry.get("mcp")), (Some(true), None));
    assert!(!tmp.path().join("mcp").join(format!("{}.json", h.id)).exists());
}

#[tokio::test]
async fn only_the_owner_of_a_group_creates_a_webhook() {
    let tmp = tempfile::tempdir().unwrap();
    let srv = start(tmp.path(), Overrides::default()).await;
    let (mama, papa) = Person::family(&srv).await;
    let son = mama.invite(&srv, "Сын").await;
    let g = papa.create_group(&srv, "Дом", &[mama.member()]).await;

    // An administrator who does not own the group, and someone outside it.
    let res = create(&srv, &mama, &g, "Чужой").await;
    assert_eq!((res.status, code(&res).as_str()), (403, "not_owner"));
    let res = create(&srv, &son, &g, "Чужой").await;
    assert_eq!((res.status, code(&res).as_str()), (404, "chat_not_found"));
    // Not a group, a bad name, an unknown field.
    let dm = fcd::ids::ChatId::direct(&srv.server_id(), &papa.user, &mama.user);
    papa.say(&srv, &mama.user, "привет").await;
    let body = json!({ "chat": dm.to_string(), "name": "Личный" }).to_string();
    let res = papa.send(&srv, "POST", "/v1/hooks", Some(&body)).await;
    assert_eq!((res.status, code(&res).as_str()), (404, "chat_not_found"));
    assert_eq!(create(&srv, &papa, &g, "  ").await.status, 400);
    let body = json!({ "chat": g.chat.to_string(), "name": "x", "levels": ["read"] }).to_string();
    assert_eq!(papa.send(&srv, "POST", "/v1/hooks", Some(&body)).await.status, 400);
    assert_eq!(
        papa.send(&srv, "GET", "/v1/hooks?chat=nonsense", None).await.status,
        400
    );
    assert!(hooks_of(&srv, &papa, &g).await.is_empty());

    // Ten in one group.
    for i in 0..10 {
        assert_eq!(create(&srv, &papa, &g, &format!("Вебхук {i}")).await.status, 201, "{i}");
    }
    let res = create(&srv, &papa, &g, "Лишний").await;
    assert_eq!((res.status, code(&res).as_str()), (409, "too_many"));

    // An administrator sees every webhook of the family and may delete any; others only their groups'.
    let all = mama.send(&srv, "GET", "/v1/hooks", None).await.json();
    assert_eq!(all["hooks"].as_array().unwrap().len(), 10);
    let none = son.send(&srv, "GET", "/v1/hooks", None).await.json();
    assert_eq!(none["hooks"], json!([]));
    let id = all["hooks"][0]["id"].as_str().unwrap();
    assert_eq!(all["hooks"][0]["mine"], false);
    let res = mama.send(&srv, "DELETE", &format!("/v1/hooks/{id}"), None).await;
    assert_eq!(res.status, 204);
    assert_eq!(hooks_of(&srv, &papa, &g).await.len(), 9);
    assert_eq!(
        mama.send(&srv, "DELETE", "/v1/hooks/nosuchhook", None).await.status,
        404
    );
}

#[tokio::test]
async fn a_webhook_follows_the_group_to_its_new_owner() {
    let tmp = tempfile::tempdir().unwrap();
    let srv = start(tmp.path(), Overrides::default()).await;
    let (mama, papa) = Person::family(&srv).await;
    let g = papa.create_group(&srv, "Дом", &[mama.member()]).await;
    let (h, g) = hook(&srv, &papa, g, "Сборки").await;
    assert_eq!(post_json(&srv, &h, json!({ "text": "раз" })).await.status, 200);

    let change =
        fcd::client::group::transfer_group_ownership(&g.state, &papa.keys, &g.secret, &mama.user, &mut system_rng)
            .unwrap();
    let g = papa.change_group(&srv, &g, change).await;
    // The new owner manages it; the creator still may.
    assert_eq!(hooks_of(&srv, &mama, &g).await[0]["mine"], true);
    assert_eq!(hooks_of(&srv, &papa, &g).await[0]["mine"], true);
    let res = mama
        .send(&srv, "POST", &format!("/v1/hooks/{}/token", h.id), None)
        .await;
    assert_eq!(res.status, 200, "{}", String::from_utf8_lossy(&res.body));
    let fresh = Hook {
        id: h.id.clone(),
        token: res.json()["token"].as_str().unwrap().to_string(),
        user: h.user,
    };
    assert_eq!(post_json(&srv, &fresh, json!({ "text": "два" })).await.status, 200);
    assert_eq!(post_json(&srv, &h, json!({ "text": "три" })).await.status, 404);

    // An administrator removes the identity from the family: the address says it is gone.
    let res = mama
        .send(&srv, "DELETE", &format!("/v1/admin/users/{}", h.user), None)
        .await;
    assert!(res.status == 200 || res.status == 204, "{}", res.status);
    let res = post_json(&srv, &fresh, json!({ "text": "четыре" })).await;
    assert_eq!((res.status, code(&res).as_str()), (410, "hook_gone"));
    assert_eq!(hooks_of(&srv, &mama, &g).await[0]["active"], false);
}

#[tokio::test]
async fn sixty_messages_a_minute_and_ten_wrong_addresses() {
    let tmp = tempfile::tempdir().unwrap();
    let srv = start(tmp.path(), Overrides::default()).await;
    let (mama, papa) = Person::family(&srv).await;
    let g = mama.create_group(&srv, "Дом", &[papa.member()]).await;
    let (h, _g) = hook(&srv, &mama, g, "Шумный").await;
    for i in 0..60 {
        let res = post(&srv, &h.path(), "text/plain", &format!("сообщение {i}")).await;
        assert_eq!(res.status, 200, "{i}: {}", String::from_utf8_lossy(&res.body));
    }
    let res = post(&srv, &h.path(), "text/plain", "лишнее").await;
    assert_eq!((res.status, code(&res).as_str()), (429, "rate_limited"));
    assert!(res.header("retry-after").is_some());

    // Guessing addresses is counted with wrong codes and tokens: ten a minute from one address.
    for i in 0..10 {
        let res = post(&srv, &format!("/hooks/fch_guess{i}"), "text/plain", "x").await;
        assert_eq!((res.status, code(&res).as_str()), (404, "unknown_hook"), "{i}");
    }
    let res = post(&srv, "/hooks/fch_guess", "text/plain", "x").await;
    assert_eq!(res.status, 429);
}

#[tokio::test]
async fn webhooks_switched_off() {
    let tmp = tempfile::tempdir().unwrap();
    let srv = start(tmp.path(), Overrides::default()).await;
    let (mama, papa) = Person::family(&srv).await;
    let g = mama.create_group(&srv, "Дом", &[papa.member()]).await;
    let (h, g) = hook(&srv, &mama, g, "Сборки").await;
    srv.stop().await;

    let off = Overrides {
        webhooks: Some(false),
        ..Default::default()
    };
    let srv = open(tmp.path(), off).await;
    assert_eq!(get(&srv.url("/v1/hello")).await.json()["webhooks"], false);
    let res = post_json(&srv, &h, json!({ "text": "выключено" })).await;
    assert_eq!((res.status, code(&res).as_str()), (404, "webhooks_disabled"));
    let res = mama.send(&srv, "GET", "/v1/hooks", None).await;
    assert_eq!((res.status, code(&res).as_str()), (404, "webhooks_disabled"));
    let res = create(&srv, &mama, &g, "Ещё").await;
    assert_eq!((res.status, code(&res).as_str()), (404, "webhooks_disabled"));
    srv.stop().await;

    // Switched on again: what was created works. MCP being off does not matter.
    let no_mcp = Overrides {
        mcp: Some(false),
        ..Default::default()
    };
    let srv = open(tmp.path(), no_mcp).await;
    assert_eq!(post_json(&srv, &h, json!({ "text": "снова" })).await.status, 200);
    assert_eq!(hooks_of(&srv, &mama, &g).await.len(), 1);
}
