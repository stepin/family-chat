# Webhooks

A webhook lets a program write into the family chat: a smart home, server monitoring, a backup script, a build. The
program sends an ordinary request to the webhook's address, and the text appears in a group. Slack's incoming
webhooks work the same way, and the request format is compatible with them. All of it is built into `fcd`: there is
no separate program or second process.

```sh
curl -d '{"text": "The backup is done"}' https://chat.example.org/hooks/fch_…
```

## Trust first

A group's chat is encrypted, and the server cannot write into it by itself: that takes a member's key. So a webhook
is a member of the group with an identity and a name of its own, and the server keeps its key.

- **The server can read a group that has a webhook**, from the moment the webhook is added. The webhook does not get
  the group's earlier messages. Whoever runs the server or gets a copy of the data folder can do the same.
- This is true for groups with webhooks only. Direct chats and groups without webhooks stay closed to the server, as
  before.
- Members can see it: the webhook is marked "webhook" in the member list, and the group's info says that the server
  can read the group.
- A webhook's address works without a password. Whoever knows the address writes into the group. Keep it like a
  password.

If you do not want to open the family's main group to the server, make a separate group for notifications.

More: [security](SECURITY-MODEL.md#webhooks).

## How to create one

The owner of the group creates a webhook. You do not have to be a family administrator.

1. Open the group and tap its picture at the top: "Group info" opens.
2. In the **Webhooks** section enter a name (messages are signed with it, "Monitoring" for example) and press
   "Create a webhook…". The app explains what it means and asks you to confirm.
3. The app shows the **address** and an example command. The address is shown once: the app does not keep it. If you
   lose it, press "New address"; the old one stops working at once.
4. Try it: run the example, and a message appears in the group.

The address: `https://<server>/hooks/<token>`, for a family at `/f/<id>`: `https://<server>/f/<id>/hooks/<token>`.

## What to send

A `POST` request to the webhook's address. The server understands three kinds of body:

| Kind | Example body | Handy for |
|---|---|---|
| JSON | `{"text": "The disk is 91% full"}` | programs that know Slack webhooks; your own scripts |
| Plain text | `The disk is 91% full` | `curl`, cron, the shell |
| Slack form | `payload={"text": "…"}` (form-encoded) | old programs made for Slack |

The server tells the kind from the body, not from the `Content-Type` header: a JSON object is JSON, anything else is
the text. That is why `curl -d` works, which calls everything a form.

```sh
# JSON
curl -d '{"text": "The disk is 91% full"}' https://chat.example.org/hooks/fch_…

# Plain text, several lines from another command included
df -h / | curl --data-binary @- -H 'Content-Type: text/plain' https://chat.example.org/hooks/fch_…
```

```python
import json, urllib.request

urllib.request.urlopen(urllib.request.Request(
    "https://chat.example.org/hooks/fch_…",
    data=json.dumps({"text": "The build passed"}).encode(),
    headers={"Content-Type": "application/json"},
))
```

The answer is 200: `{"ok": true, "id": 123, "time": "2026-11-21T10:15:00Z"}`. An error: a status and
`{"error": "<code>", "message": "…"}` (see "If it does not work").

### Programs made for Slack

A program that knows Slack's incoming webhooks (Grafana, Alertmanager, Uptime Kuma, GitLab and others) can be
pointed at a webhook's address unchanged. The text is taken from the Slack message:

- `text`;
- from `blocks`: `text.text` of each block and `text` of its `fields`;
- from `attachments`: `pretext`, `title`, `text` and `fields` (as "title: value"); `fallback` only when the
  attachment has nothing else.

The lines are joined into one message, repeats are dropped. The rest is not used: `username`, `channel`, icons,
colours, buttons. Slack markup (`*bold*`, `<address|text>`) is not converted, the text is shown as it is; the app
turns addresses in it into links.

### Limits

- A request body is up to 64 KB, otherwise 413.
- A message text is up to 16,384 bytes. A longer one is cut and ends with "…".
- One webhook sends at most 60 messages a minute, then 429 with a `Retry-After` header.
- Up to 10 webhooks in one group. Webhooks and [AI assistants](MCP.md) together: up to 50 in a family.

## What a webhook cannot do

- **Answer or read.** A webhook only writes. There is no request a program could read the group with. If you want
  someone to talk to, connect an [AI assistant](MCP.md).
- **Send files and pictures.** Text only ([TODOS.md](../../TODOS.md)).
- **Write into another group or a direct chat.** One webhook writes into one group. Create another for another
  group.
- **Change its name.** Delete the webhook and create a new one with the name you want.
- **Call your addresses.** These are incoming webhooks: the family's server does not contact anything itself.

## Managing

- **A new address** and **deleting**: the owner of the group and whoever created the webhook. A family administrator
  can delete any webhook.
- **Deleting** cannot be undone: the address stops working, the server erases the key, the webhook leaves the group
  and the family. Its messages stay in the group.
- If you take a webhook out of the group with "Remove from group", its address answers 409 `not_in_group`. The
  Webhooks section then offers "Put it back in the group".
- When the group is handed to a new owner, the new owner manages its webhooks.
- A webhook cannot be made the owner of a group and cannot be written to directly: the app does not offer it in its
  lists.

## Server settings

Webhooks are on by default. To switch them off: `--webhooks false`, `FCD_WEBHOOKS=false` or `webhooks = false` in
`config.toml`, then restart. Webhook addresses then answer 404 and the section in the app says that webhooks are
switched off; existing webhooks stay on disk and work again when it is switched back on. The setting does not depend
on `mcp`.

- The keys of webhooks are in the family's data folder, in `mcp/`, next to the keys of AI assistant connections. A
  backup of the data folder holds these keys: keep it as carefully as the server itself.
- While a family has neither webhooks nor AI assistant connections, the server keeps nobody's keys.
- Behind a reverse proxy nothing special is needed: the path `/hooks/…` is passed like the rest. For wrong addresses
  to be counted per client address and not per proxy, set `trust_forwarded_for = true`, as for codes.
- **The proxy's log.** The token is part of the address, so it ends up in the reverse proxy's access log. Keep those
  logs like a secret, or do not log the path for `/hooks/`. `fcd` itself does not log a webhook's address: only
  which webhook wrote into which group, without the text.

## For developers

- `POST <family>/hooks/<token>`. The token: the prefix `fch_` and 32 random bytes in base64url. The server stores
  only the SHA-256 of the token. Other methods answer 405.
- The body is UTF-8. Its kind is decided like this: a form's `payload` field (`application/x-www-form-urlencoded`)
  and a body with `Content-Type: application/json` must be a JSON object; otherwise a body that starts with `{` and
  parses as a JSON object is JSON, and anything else is the text.
- The address has no CORS headers: it is for programs, not for pages of websites.
- An unknown address answers 404 and is counted against the client address together with wrong codes: ten a minute,
  then 429 ([API](../API.md#15-ограничение-частоты), in Russian).
- The server writes the message itself: it encrypts and signs it with the webhook's key, using the second
  implementation of the protocol, in Rust (`server/src/client/`), the one that also acts for AI assistants. The apps
  verify it like any other message.
- The app's requests for managing webhooks: [API, section 10c](../API.md#10c-вебхуки) (in Russian).

## If it does not work

| What you see | What it means |
|---|---|
| 400 `no_text` | the request has no text: an empty body, or JSON without `text` |
| 400 `bad_request` | the body is not UTF-8, or it claims to be JSON and is not a JSON object |
| 404 `unknown_hook` | the address is wrong, was replaced with a new one, or the webhook was deleted |
| 404 `webhooks_disabled` | webhooks are switched off in the server settings |
| 409 `not_in_group` | the webhook is not in the group: the owner of the group presses "Put it back in the group" |
| 410 `hook_gone` | the webhook was removed from the family: delete it and create a new one |
| 413 `too_large` | the body is larger than 64 KB |
| 429 `rate_limited` | more than 60 messages a minute, or too many wrong addresses from this client address |
| 507 `storage_full` | the server's disk is low on space |
