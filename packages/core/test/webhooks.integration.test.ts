// Webhooks against a real fcd: the owner of a group creates one in the app's
// core, a program posts a text to its address, and every member's app reads
// the message, signed by the webhook's identity and verified like any other.

import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { createCore, type AccountView, type CoreOptions, type FamilyChatCore } from '../src/core.ts';
import { until, type Readable } from '../src/util/readable.ts';
import type { MessageView } from '../src/views.ts';
import { Fcd } from './integration/fcd.ts';
import { FAST, memDb } from './support/helpers.ts';

function waitFor<T>(store: Readable<T>, predicate: (v: T) => boolean, ms = 15_000): Promise<T> {
  return Promise.race([until(store, predicate), new Promise<T>((_, reject) => setTimeout(() => reject(new Error('timed out')), ms))]);
}

const fcd = new Fcd();
const cores: FamilyChatCore[] = [];

function core(options: Partial<CoreOptions> = {}): FamilyChatCore {
  const c = createCore({ db: memDb(), ...FAST, ...options });
  cores.push(c);
  return c;
}

function view(x: FamilyChatCore, acc: AccountView, chat: string, pred: (l: MessageView[]) => boolean): Promise<MessageView[]> {
  return waitFor(x.chat(acc.id, chat).messages, pred);
}

function post(url: string, body: string, contentType: string): Promise<Response> {
  return fetch(url, { method: 'POST', headers: { 'Content-Type': contentType }, body });
}

/** Warnings the app wrote while verifying events: none are expected. */
async function complaints(x: FamilyChatCore): Promise<string[]> {
  return (await x.db.diagnostics.toArray()).filter((d) => d.kind === 'verify' || d.kind === 'gap').map((d) => `${d.kind}: ${d.message}`);
}

let a: FamilyChatCore;
let b: FamilyChatCore;
let accA: AccountView;
let accB: AccountView;

beforeAll(async () => {
  await fcd.start();
  a = core();
  b = core();
  await a.start();
  await b.start();
  accA = await a.setUpFamily({ serverUrl: fcd.url, serverCode: fcd.adminCode, name: 'Мама' });
  accB = await b.join({ serverUrl: fcd.url, code: { invite: (await a.admin.createInvite(accA.id)).code }, name: 'Папа' });
});

afterAll(async () => {
  for (const x of cores.splice(0)) await x.close().catch(() => undefined);
  await fcd.dispose();
});

describe('webhooks against fcd', () => {
  it('the owner of a group creates a webhook and a program writes into the group', async () => {
    expect((await b.serverInfo(fcd.url)).webhooks).toBe(true);
    // Papa is not an administrator of the family: owning the group is enough.
    await b.refreshMembers(accB.id);
    const chat = await b.createGroup(accB.id, 'Дом', [accA.userId]);
    const before = await b.send(accB.id, chat, 'до вебхука');
    await view(b, accB, chat, (l) => l.some((m) => m.msgId === before && m.gseq !== null));
    expect(await b.webhooks.list(accB.id, chat)).toEqual([]);

    const made = await b.webhooks.create(accB.id, chat, 'Мониторинг');
    expect(made.url.startsWith(`${fcd.url}/hooks/fch_`)).toBe(true);
    expect([made.hook.name, made.hook.chatId, made.hook.mine, made.hook.inGroup]).toEqual(['Мониторинг', chat, true, true]);
    // Its identity is a member of the family, marked as a webhook, and of the group.
    const group = await waitFor(b.group(accB.id, chat), (g) => !!g && g.members.some((m) => m.userId === made.hook.userId));
    expect(group!.members.map((m) => m.userId).sort()).toEqual([accA.userId, accB.userId, made.hook.userId].sort());
    const bot = (await waitFor(b.members(accB.id), (l) => l.some((m) => m.userId === made.hook.userId))).find(
      (m) => m.userId === made.hook.userId,
    )!;
    expect([bot.name, bot.assistant]).toEqual(['Мониторинг', 'hook']);

    // A program posts: JSON the way Slack takes it, then the text itself.
    const first = await post(made.url, JSON.stringify({ text: 'Диск заполнен на 91%' }), 'application/json');
    expect(first.status).toBe(200);
    const sent = (await first.json()) as { ok: boolean; id: number };
    expect(sent.ok).toBe(true);
    expect((await post(made.url, 'Резервная копия готова', 'text/plain')).status).toBe(200);

    // Both apps read them as messages of the webhook, verified against the group's signed member list.
    for (const [x, acc] of [
      [a, accA],
      [b, accB],
    ] as const) {
      const l = await view(x, acc, chat, (v) => v.filter((m) => m.senderId === made.hook.userId).length === 2);
      const fromHook = l.filter((m) => m.senderId === made.hook.userId);
      expect(fromHook.map((m) => [m.body, m.outgoing])).toEqual([
        ['Диск заполнен на 91%', false],
        ['Резервная копия готова', false],
      ]);
      expect(fromHook[0]!.gseq).toBe(sent.id);
    }

    // Mama, a member, sees that the group has a webhook; she does not manage it.
    const seen = await a.webhooks.list(accA.id, chat);
    expect(seen.map((h) => [h.id, h.mine, h.inGroup, h.active])).toEqual([[made.hook.id, false, true, true]]);

    // A new address: the old one stops at once.
    const url = await b.webhooks.newUrl(accB.id, made.hook.id);
    expect(url).not.toBe(made.url);
    expect((await post(made.url, 'по старому адресу', 'text/plain')).status).toBe(404);
    expect((await post(url, 'по новому адресу', 'text/plain')).status).toBe(200);
    await view(a, accA, chat, (v) => v.some((m) => m.body === 'по новому адресу'));

    // Deleted: the address is gone, and the owner's app takes the identity out of the group.
    await b.webhooks.remove(accB.id, made.hook.id);
    expect((await post(url, 'никуда', 'text/plain')).status).toBe(404);
    expect(await b.webhooks.list(accB.id, chat)).toEqual([]);
    await waitFor(b.group(accB.id, chat), (g) => !!g && !g.members.some((m) => m.userId === made.hook.userId && !m.removed));
    // People go on writing.
    const after = await a.send(accA.id, chat, 'после вебхука');
    await view(b, accB, chat, (l) => l.some((m) => m.msgId === after));

    expect(await complaints(a)).toEqual([]);
    expect(await complaints(b)).toEqual([]);
  });

  it('only the owner of the group creates one', async () => {
    const chat = await b.createGroup(accB.id, 'Дача', [accA.userId]);
    await waitFor(a.group(accA.id, chat), (g) => !!g && g.member);
    await expect(a.webhooks.create(accA.id, chat, 'Чужой')).rejects.toMatchObject({ code: 'not_owner' });
    expect(await a.webhooks.list(accA.id, chat)).toEqual([]);
  });
});
