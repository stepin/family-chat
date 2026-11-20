<script lang="ts">
  import { tick } from 'svelte';
  import { isApiError, type Webhook } from '@family-chat/core';
  import { app } from '../lib/app.svelte.ts';
  import { copyText } from '../lib/clipboard.ts';
  import { errorText } from '../lib/errors.ts';
  import { joinNames } from '../lib/names.ts';
  import { t } from '../lib/strings.ts';

  // Webhooks of a group (docs/WEBHOOKS.md): a program posts a text to an
  // address and it appears here as a message of the webhook. The owner of the
  // group creates them, after reading that the server holds the webhook's key
  // and can read the group from then on. Every member sees that the group has
  // webhooks. An address is shown once and kept nowhere on the device.
  let {
    accountId,
    chatId,
    canManage,
    admin,
    memberCount,
  }: { accountId: string; chatId: string; canManage: boolean; admin: boolean; memberCount: number } = $props();

  /** null: not known yet; false: switched off on the server; 'old': a server without webhooks. */
  let enabled = $state<boolean | 'old' | null>(null);
  let list = $state<Webhook[]>([]);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let status = $state<string | null>(null);
  let name = $state(t.webhooks.nameDefault);
  /** The address just issued: shown until the person hides it or leaves the screen (it is kept nowhere). */
  let issued = $state<{ name: string; url: string } | null>(null);

  type Dialog = { readonly kind: 'create'; readonly name: string } | { readonly kind: 'remove'; readonly hook: Webhook };
  let dialog: HTMLDialogElement | undefined = $state();
  let dlg = $state.raw<Dialog | null>(null);
  let opener: HTMLElement | null = null;

  const example = $derived(issued ? `curl -d '{"text": "${t.webhooks.exampleText}"}' ${issued.url}` : '');
  const visible = $derived(enabled === true ? canManage || list.length > 0 : enabled === false && canManage);

  function problem(e: unknown): string {
    if (isApiError(e, 'webhooks_disabled')) return t.webhooks.off;
    if (isApiError(e, 'too_many')) return t.webhooks.tooMany;
    if (isApiError(e, 'not_owner') || isApiError(e, 'not_allowed')) return t.webhooks.ownerOnly;
    const text = errorText(e);
    return text === t.errors.generic || text === t.errors.notServer ? t.webhooks.failed : text;
  }

  async function load(): Promise<void> {
    try {
      list = await app.core.webhooks.list(accountId, chatId);
      enabled = true;
    } catch (e) {
      if (isApiError(e, 'webhooks_disabled')) enabled = false;
      else if (isApiError(e, 'not_found')) enabled = 'old';
      else app.log('warn', 'webhooks', 'listing webhooks failed', e);
    }
  }

  // Again whenever the group's members change: a webhook was added to it or taken out.
  $effect(() => {
    void memberCount;
    void load();
  });

  function open(next: Dialog, e: Event): void {
    opener = (e instanceof SubmitEvent ? (e.submitter as HTMLElement | null) : (e.currentTarget as HTMLElement | null)) ?? null;
    dlg = next;
    error = null;
    status = null;
    dialog?.showModal();
  }

  function askCreate(e: SubmitEvent): void {
    e.preventDefault();
    const wanted = name.trim();
    if (wanted === '') return;
    open({ kind: 'create', name: wanted }, e);
  }

  async function show(hookName: string, url: string): Promise<void> {
    issued = { name: hookName, url };
    await load();
    // The address panel is new on the screen: the focus goes to it, so a screen reader hears it.
    await tick();
    document.getElementById('webhook-url-title')?.focus();
  }

  async function create(): Promise<void> {
    if (dlg?.kind !== 'create' || busy) return;
    const wanted = dlg.name;
    busy = true;
    error = null;
    try {
      const made = await app.core.webhooks.create(accountId, chatId, wanted);
      dialog?.close();
      name = t.webhooks.nameDefault;
      await show(made.hook.name, made.url);
    } catch (e) {
      error = problem(e);
      app.log('warn', 'webhooks', 'creating a webhook failed', e);
    } finally {
      busy = false;
    }
  }

  async function newUrl(h: Webhook): Promise<void> {
    if (busy) return;
    busy = true;
    error = null;
    status = null;
    try {
      await show(h.name, await app.core.webhooks.newUrl(accountId, h.id));
    } catch (e) {
      error = problem(e);
      app.log('warn', 'webhooks', 'issuing a new address failed', e);
    } finally {
      busy = false;
    }
  }

  async function addToGroup(h: Webhook): Promise<void> {
    if (busy) return;
    busy = true;
    error = null;
    status = null;
    try {
      await app.core.webhooks.addToGroup(accountId, h);
      await load();
    } catch (e) {
      error = problem(e);
      app.log('warn', 'webhooks', 'adding a webhook to its group failed', e);
    } finally {
      busy = false;
    }
  }

  async function remove(): Promise<void> {
    if (dlg?.kind !== 'remove' || busy) return;
    const h = dlg.hook;
    busy = true;
    error = null;
    try {
      await app.core.webhooks.remove(accountId, h.id);
      dialog?.close();
      if (issued?.name === h.name) issued = null;
      status = t.webhooks.removed;
      await load();
    } catch (e) {
      error = problem(e);
      app.log('warn', 'webhooks', 'deleting a webhook failed', e);
    } finally {
      busy = false;
    }
  }

  async function copy(text: string): Promise<void> {
    status = (await copyText(text)) ? t.common.copied : t.common.copyFailed;
  }
</script>

{#if visible}
  <section class="section" aria-labelledby="webhooks-title" data-testid="webhooks">
    <h2 id="webhooks-title">{t.webhooks.title}</h2>
    {#if enabled === false}
      <p class="notice" role="status" data-testid="webhooks-off">{t.webhooks.off}</p>
    {:else}
      {#if canManage}
        <p>{t.webhooks.lead}</p>
        <p class="muted">{t.webhooks.trust}</p>
      {:else}
        <p class="notice" role="note" data-testid="webhooks-note">{t.webhooks.memberNote(joinNames(list.map((h) => h.name)))}</p>
      {/if}

      {#if issued}
        <div class="issued stack" data-testid="webhook-issued">
          <h3 id="webhook-url-title" tabindex="-1">{t.webhooks.urlTitle(issued.name)}</h3>
          <p>{t.webhooks.urlLead}</p>
          <div class="field">
            <label for="webhook-url">{t.webhooks.urlLabel}</label>
            <input id="webhook-url" class="input mono" type="text" readonly value={issued.url} autocomplete="off" data-testid="webhook-url" />
          </div>
          <div class="field">
            <label for="webhook-example">{t.webhooks.exampleLabel}</label>
            <textarea id="webhook-example" class="input mono" readonly rows="4" data-testid="webhook-example">{example}</textarea>
          </div>
          <div class="row wrap">
            <button class="btn" type="button" onclick={() => copy(issued!.url)}>{t.webhooks.copyUrl}</button>
            <button class="btn secondary" type="button" onclick={() => copy(example)}>{t.webhooks.copyExample}</button>
            <button class="btn secondary" type="button" onclick={() => (issued = null)}>{t.webhooks.urlDone}</button>
          </div>
        </div>
      {/if}

      {#if status}<p class="status" role="status">{status}</p>{/if}
      {#if error && !dialog?.open}<p class="error-text" role="alert">{error}</p>{/if}

      {#if list.length > 0}
        <ul class="hooks">
          {#each list as h (h.id)}
            <li data-testid="webhook">
              <span class="text">
                <span class="name">{h.name}</span>
                {#if !h.active}
                  <span class="muted small">{t.webhooks.inactive}</span>
                {:else if !h.inGroup}
                  <span class="muted small">{t.webhooks.notInGroup}</span>
                {/if}
              </span>
              <span class="actions">
                {#if canManage && h.active && !h.inGroup}
                  <button class="btn secondary small" type="button" disabled={busy} onclick={() => addToGroup(h)}>{t.webhooks.addToGroup}</button>
                {/if}
                {#if h.mine && h.active}
                  <button class="btn secondary small" type="button" disabled={busy} title={t.webhooks.newUrlHint} data-testid="webhook-new-url" onclick={() => newUrl(h)}>
                    {t.webhooks.newUrl}
                  </button>
                {/if}
                {#if h.mine || admin}
                  <button class="btn danger small" type="button" disabled={busy} data-testid="webhook-remove" onclick={(e) => open({ kind: 'remove', hook: h }, e)}>
                    {t.webhooks.remove}
                  </button>
                {/if}
              </span>
            </li>
          {/each}
        </ul>
      {:else if canManage}
        <p class="muted" data-testid="webhooks-none">{t.webhooks.none}</p>
      {/if}

      {#if canManage}
        <form class="stack" onsubmit={askCreate}>
          <div class="field">
            <label for="webhook-name">{t.webhooks.nameLabel}</label>
            <input id="webhook-name" class="input" type="text" maxlength="64" required aria-describedby="webhook-name-hint" bind:value={name} />
            <p id="webhook-name-hint" class="muted small">{t.webhooks.nameHint}</p>
          </div>
          <button class="btn secondary" type="submit" disabled={busy || name.trim() === ''} data-testid="create-webhook">{t.webhooks.create}</button>
        </form>
      {/if}
    {/if}
  </section>
{/if}

<dialog
  bind:this={dialog}
  aria-labelledby="webhook-dialog-title"
  onclose={() => {
    dlg = null;
    // The close event may come after the new address took the focus: it keeps it.
    if (document.activeElement?.id !== 'webhook-url-title') opener?.focus();
  }}
>
  {#if dlg?.kind === 'create'}
    <div class="stack">
      <h2 id="webhook-dialog-title">{t.webhooks.confirmTitle(dlg.name)}</h2>
      <ul class="points">
        {#each t.webhooks.confirmPoints as p, i (i)}<li>{p}</li>{/each}
      </ul>
      {#if error}<p class="error-text" role="alert">{error}</p>{/if}
      <div class="row end">
        <button class="btn secondary" type="button" disabled={busy} onclick={() => dialog?.close()}>{t.common.cancel}</button>
        <button class="btn" type="button" disabled={busy} data-testid="create-webhook-confirm" onclick={create}>
          {busy ? t.webhooks.creating : t.webhooks.confirmButton}
        </button>
      </div>
    </div>
  {:else if dlg?.kind === 'remove'}
    <div class="stack">
      <h2 id="webhook-dialog-title">{t.webhooks.removeTitle(dlg.hook.name)}</h2>
      <p>{t.webhooks.removeText}</p>
      {#if error}<p class="error-text" role="alert">{error}</p>{/if}
      <div class="row end">
        <button class="btn secondary" type="button" disabled={busy} onclick={() => dialog?.close()}>{t.common.cancel}</button>
        <button class="btn danger" type="button" disabled={busy} data-testid="webhook-remove-confirm" onclick={remove}>{t.webhooks.remove}</button>
      </div>
    </div>
  {/if}
</dialog>

<style>
  .section p,
  .issued h3 {
    margin: 0;
  }

  .points {
    margin: 0;
    padding-left: var(--sp-5);
  }

  .points li + li {
    margin-top: var(--sp-1);
  }

  .issued {
    padding: var(--sp-4);
    border-radius: var(--r-m);
    background: var(--accent-soft);
    color: var(--on-accent-soft);
  }

  .issued textarea {
    resize: vertical;
    min-height: calc(var(--touch) * 1.5);
    overflow-wrap: anywhere;
  }

  .hooks {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .hooks li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
    min-height: 56px;
    padding: var(--sp-1) 0;
    border-top: 1px solid var(--line);
  }

  .hooks li:first-child {
    border-top: 0;
  }

  .text {
    display: flex;
    flex-direction: column;
    flex: 1 1 12rem;
    min-width: 0;
  }

  .name {
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }

  .wrap {
    flex-wrap: wrap;
  }

  .end {
    justify-content: flex-end;
  }

  .section form .btn {
    align-self: flex-start;
  }
</style>
