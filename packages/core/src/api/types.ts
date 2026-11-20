// Wire types of the fcd API (docs/API.md). Binary values are already decoded
// where the client needs bytes (event bodies); envelopes stay as strings.

import type { SignedEnvelope } from '@family-chat/protocol';

export interface Hello {
  readonly protocol: number;
  readonly server: string;
  readonly version: string;
  /** Git commit of the server build; null when unknown. */
  readonly commit: string | null;
  readonly serverId: string;
  readonly familyName: string;
  readonly retentionDays: number;
  readonly maxFileMb: number;
  readonly push: boolean;
  readonly vapidPublicKey: string | null;
  /** Server clock, ms. */
  readonly time: number;
  readonly maxEventBytes: number;
  /** The family has a join code that works (a setup or recovery code). */
  readonly adminCodeActive: boolean;
  /**
   * Only at the root address of a fcd 1.0+: the root family is set up.
   * Undefined at `/f/<id>` and from 0.1.0 servers.
   */
  readonly rootSetUp?: boolean;
  /** The server has a Telegram bot token: sticker sets load by link (false from older servers). */
  readonly telegramStickers: boolean;
  /** AI assistants can be connected over MCP (false from older servers and when switched off). */
  readonly mcp: boolean;
  /** Webhooks can be created for groups (false from older servers and when switched off). */
  readonly webhooks: boolean;
  /** Limits (docs/API.md 1.7). */
  readonly maxPartBytes: number;
  readonly maxBlobBytes: number;
  readonly maxAvatarBytes: number;
  readonly maxStateBytes: number;
  readonly maxSealedKeyBytes: number;
  readonly maxGroupMembers: number;
}

export type JoinCode = { readonly invite: string } | { readonly adminCode: string };

export type JoinRequest = JoinCode & {
  readonly identity: SignedEnvelope;
  readonly profile: SignedEnvelope;
  readonly devId: string;
};

/** Answer of `join` and `auth/device`. The token is a secret. */
export interface IssuedToken {
  readonly token: string;
  readonly userId: string;
  readonly devId: string;
  readonly admin: boolean;
}

export interface Challenge {
  readonly nonce: string;
  readonly expiresAt: number;
}

export interface UserEntry {
  readonly userId: string;
  readonly identity: SignedEnvelope;
  /** null only for data damaged on the server's disk. */
  readonly profile: SignedEnvelope | null;
  readonly admin: boolean;
  readonly removed: boolean;
  /** Revocation envelope, exactly as its owner sent it; null or absent when not revoked. */
  readonly revoked?: SignedEnvelope | null;
  /**
   * The server holds this identity's keys (docs/MCP.md, docs/WEBHOOKS.md):
   * `helper` is an AI assistant with an identity of its own, `me` a member
   * who connected one to theirs, `hook` the identity of a webhook. Null when
   * none of these (and from older servers).
   */
  readonly assistant?: ServerHeldKind | null;
}

export interface MeEntry extends UserEntry {
  readonly devId: string;
  readonly push: boolean;
}

export interface ChatEntry {
  readonly chatId: string;
  readonly kind: 'dm' | 'group';
  readonly members: readonly string[];
  /** Group owner; null for a direct chat. */
  readonly owner: string | null;
  /** Group state version; null for a direct chat. */
  readonly version: number | null;
  readonly epoch: number;
  readonly createdAt: number;
  readonly lastGseq: number | null;
  readonly lastTime: number | null;
}

export interface PostEventInput {
  readonly chatId: string;
  /** Message id, sent as `Idempotency-Key`. */
  readonly msgId: string;
  readonly epoch: number;
  readonly body: Uint8Array;
  /** The event is not worth a notification (`X-FC-Push: none`): edits, deletions, reactions. */
  readonly silent?: boolean;
}

/** An element of `GET /v1/packs`. The manifest is verified by the caller. */
export interface PackEntry {
  readonly packId: string;
  readonly owner: string;
  readonly manifest: SignedEnvelope;
  readonly publishedAt: number | null;
  readonly bytes: number;
}

export interface PostEventResult {
  readonly gseq: number;
  readonly time: number;
  readonly duplicate: boolean;
}

export interface ServerEvent {
  readonly gseq: number;
  readonly time: number;
  readonly chatId: string;
  readonly senderId: string;
  readonly devId: string;
  readonly epoch: number;
  readonly msgId: string;
  readonly body: Uint8Array;
  /** Deleted for everyone on the server: the body is empty, only the header is left. */
  readonly deleted?: true;
}

/** A server notice (docs/API.md 7): unencrypted, written by the server itself. */
export interface ServerNotice {
  readonly gseq: number;
  readonly time: number;
  readonly chatId: string;
  /** `type` and the public fields, as the server sent them (unknown types are kept as is). */
  readonly notice: NoticeBody;
}

export type NoticeBody =
  | {
      readonly type: 'group_created';
      readonly by: string;
      readonly owner: string;
      readonly members: readonly string[];
      readonly version: number;
      readonly epoch: number;
    }
  | {
      readonly type: 'group_state';
      readonly by: string;
      readonly owner: string;
      readonly members: readonly string[];
      readonly version: number;
      readonly epoch: number;
      readonly added: readonly string[];
      readonly removed: readonly string[];
    }
  | {
      readonly type: 'member_left';
      readonly userId: string;
      readonly members: readonly string[];
      readonly version: number;
      readonly epoch: number;
    }
  | { readonly type: 'member_removed' | 'member_revoked'; readonly userId: string }
  /** An event was deleted for everyone on the server. A hint only: local copies go away by the signed `delete` payload. */
  | { readonly type: 'event_deleted'; readonly gseq: number; readonly senderId: string; readonly msgId: string; readonly by: string };

export interface EventsPage {
  /** Encrypted events of members (`kind: "event"`). */
  readonly events: readonly ServerEvent[];
  /** Server notices of known types (`kind: "notice"`); unknown ones are dropped. */
  readonly notices: readonly ServerNotice[];
  /** `GET /v1/events`: the next `after`; history: the oldest gseq in the page. */
  readonly cursor: number;
  readonly more: boolean;
  readonly oldestGseq: number;
  /** Server time of the oldest record still on the server; null when the log is empty or unknown. */
  readonly oldestTime: number | null;
}

export interface EventsQuery {
  readonly after?: number;
  readonly limit?: number;
  /** Seconds, 0-30. */
  readonly wait?: number;
}

export interface HistoryQuery {
  readonly before?: number;
  readonly limit?: number;
}

/** Shape of `PushSubscription.toJSON()`. */
export interface PushSubscriptionInput {
  readonly endpoint: string;
  readonly keys: { readonly p256dh: string; readonly auth: string };
  readonly expirationTime?: number | null;
}

/** A new invitation. `code` is shown once and is a secret until used. */
/** What an MCP connection may do (docs/MCP.md). `read` and `write` are on for a new one. */
export type McpLevel = 'read' | 'write' | 'files' | 'admin' | 'destructive';

export const MCP_LEVELS: readonly McpLevel[] = ['read', 'write', 'files', 'admin', 'destructive'];

/** `helper`: an identity of its own, kept by the server. `me`: a member's own identity. */
export type McpMode = 'helper' | 'me';

/** Why the server holds an identity's keys: an MCP connection, or a webhook (`hook`). */
export type ServerHeldKind = McpMode | 'hook';

/** An MCP connection as `GET /v1/mcp` lists it. The token is never part of it. */
export interface McpConnection {
  readonly id: string;
  readonly name: string;
  readonly mode: McpMode;
  /** The identity the connection acts as. */
  readonly userId: string;
  readonly levels: readonly McpLevel[];
  readonly createdBy: string;
  readonly createdAt: number;
  /** I may change it (my own identity's, or a helper when I am an administrator). */
  readonly mine: boolean;
  /** The identity is still in the family and not revoked. */
  readonly active: boolean;
}

/** A new connection: its bearer token is in this answer and nowhere else. */
export interface NewMcpConnection {
  readonly connection: McpConnection;
  readonly token: string;
}

/**
 * A webhook of a group (docs/WEBHOOKS.md): a member of the family whose key
 * the server holds; what a program sends to the webhook's address becomes
 * its message in the group. The address is never part of this.
 */
export interface Webhook {
  readonly id: string;
  /** The name its messages are signed with. */
  readonly name: string;
  /** The group it writes into. */
  readonly chatId: string;
  /** The webhook's identity: a member of the family and, once added, of the group. */
  readonly userId: string;
  readonly createdBy: string;
  readonly createdAt: number;
  /** I may give it a new address or delete it (I own its group, or I created it). */
  readonly mine: boolean;
  /** Its identity is still in the family. */
  readonly active: boolean;
  /** Its identity is a member of the group: it can write. */
  readonly inGroup: boolean;
}

/** A new webhook, or a new address of one: `url` is in this answer and nowhere else. */
export interface NewWebhook {
  readonly hook: Webhook;
  /** The address a program posts to. It is the secret: whoever knows it writes into the group. */
  readonly url: string;
}

export interface NewInvite {
  readonly id: string;
  readonly code: string;
  readonly createdAt: number;
  readonly expiresAt: number;
}

export interface InviteInfo {
  readonly id: string;
  readonly createdAt: number;
  readonly expiresAt: number;
  readonly createdBy: string;
  readonly usedAt: number | null;
  readonly usedBy: string | null;
}

export interface AdminDevice {
  readonly devId: string;
  readonly createdAt: number;
  readonly push: boolean;
}

export interface AdminUser {
  readonly userId: string;
  readonly name: string | null;
  readonly admin: boolean;
  readonly removed: boolean;
  readonly removedAt: number | null;
  readonly revoked: boolean;
  readonly revokedAt: number | null;
  readonly devices: readonly AdminDevice[];
}

/** `GET /v1/check/wait` (server check). */
export interface CheckWaitResult {
  readonly seconds: number;
  readonly startedAt: number;
  readonly finishedAt: number;
}

/** `POST /v1/check/push`. */
export interface CheckPushResult {
  readonly sent: boolean;
  readonly scheduled: boolean;
  /** When the delayed notification goes out, server clock, ms. */
  readonly sendAt: number | null;
}

/** `GET /v1/check/push`: the last test notification of this device. */
export interface CheckLastPush {
  readonly at: number;
  /** `sent`, or the `push_failed` reason: `gone`, `unauthorized`, `rejected`, `network`. */
  readonly result: string;
}

export interface ServerStats {
  readonly version: string;
  readonly dataBytes: number;
  readonly freeBytes: number | null;
  readonly totalBytes: number | null;
  readonly events: number;
  readonly oldestGseq: number;
  readonly lastGseq: number;
  readonly users: number;
  readonly removedUsers: number;
  readonly chats: number;
  readonly groups: number;
  readonly retentionDays: number;
  readonly push: boolean;
  /** Telegram sticker sets by link: null without a bot token. `status` is of the last real call. */
  readonly telegram: { readonly status: 'unknown' | 'ok' | 'token_rejected' | 'unavailable'; readonly bot: string | null } | null;
}

// ---- groups, keys, blobs, avatars ----

export interface SealedKeyEntry {
  readonly userId: string;
  /** Serialized `group-key` envelope (opaque for the server). */
  readonly key: string;
}

export interface CreateGroupRequest {
  readonly chatId: string;
  /** Encrypted state blob of version 1. */
  readonly state: Uint8Array;
  readonly members: readonly string[];
  readonly epoch: number;
  readonly keys: readonly SealedKeyEntry[];
}

export interface ChangeGroupRequest {
  readonly baseVersion: number;
  readonly state: Uint8Array;
  readonly members: readonly string[];
  readonly owner: string;
  readonly epoch: number;
  readonly keys: readonly SealedKeyEntry[];
}

export interface KeyEntry {
  readonly n: number;
  readonly chatId: string;
  readonly epoch: number;
  readonly version: number;
  readonly time: number;
  readonly key: string;
}

export interface KeysPage {
  readonly keys: readonly KeyEntry[];
  readonly cursor: number;
  readonly more: boolean;
}

export interface AvatarUpload {
  readonly sha256: string;
  readonly type: 'image/jpeg' | 'image/webp';
}

export interface BlobPartResult {
  readonly blobId: string;
  readonly part: number;
  readonly size: number;
  readonly total: number;
}

export interface BlobInfo {
  readonly blobId: string;
  readonly owner: string;
  readonly createdAt: number;
  readonly parts: readonly { readonly part: number; readonly size: number }[];
  readonly total: number;
  readonly maxBytes: number;
}

/** `POST /v1/invites/check`. `createdBy.name` is an unverified hint until the signed profile arrives. */
export interface InviteCheck {
  readonly status: 'valid' | 'used' | 'expired';
  readonly familyName: string;
  readonly createdBy: { readonly userId: string; readonly name: string | null; readonly gender: 'm' | 'f' };
  readonly createdAt: number;
  readonly expiresAt: number;
}

/** `GET /v1/telegram/sets/{name}`. */
export interface TelegramSet {
  readonly name: string;
  readonly title: string;
  readonly stickers: readonly { readonly id: string; readonly emoji: string | null; readonly type: 'webp' | 'tgs' }[];
  readonly skipped: { readonly video: number; readonly other: number };
}

/** `POST /v1/families`. */
export interface CreatedFamily {
  /** Null for the root family (its setup on a fresh server). */
  readonly familyId: string | null;
  /** `/f/<id>`, or `` for the root family. */
  readonly path: string;
  /** The one-time code to join as the first administrator (1 hour). */
  readonly setupCode: string;
}
