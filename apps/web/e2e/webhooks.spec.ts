// Webhooks of a group from the app: the owner of a group (not an
// administrator of the family) creates one after the warning, sees its
// address once, and a plain request to that address becomes a message in the
// group for everyone. Members see that the group has a webhook.

import { joinByLink, message, openChat, send, setupAdmin } from './support/flows.ts';
import { Fcd } from './support/fcd.ts';
import { expect, expectAccessible, test } from './support/test.ts';
import type { Page } from '@playwright/test';

const fcd = new Fcd();
const wide = { viewport: { width: 1200, height: 900 } };

test.beforeAll(async () => {
  await fcd.start();
});

test.afterAll(async () => {
  await fcd.dispose();
});

async function openInfo(page: Page): Promise<void> {
  await page.getByRole('button', { name: 'Сведения о группе' }).click();
  await expect(page.getByRole('heading', { name: 'О группе' })).toBeVisible();
}

function memberRow(page: Page, name: string) {
  return page.getByTestId('group-member').filter({ hasText: name });
}

function post(url: string, body: string, contentType = 'application/json'): Promise<Response> {
  return fetch(url, { method: 'POST', headers: { 'Content-Type': contentType }, body });
}

test('the owner of a group creates a webhook and a program writes into the group', async ({ newUser }) => {
  test.setTimeout(240_000);
  const mama = await newUser(wide);
  const { inviteLink } = await setupAdmin(mama.page, fcd, 'Мама', 'Ивановы', 'f');
  const petya = await newUser(wide);
  await joinByLink(petya.page, inviteLink, 'Петя');

  await test.step('Petya, not an administrator, creates a group', async () => {
    const page = petya.page;
    await page.getByRole('button', { name: 'Новый чат' }).click();
    await page.getByRole('button', { name: /Новая группа/ }).click();
    await page.getByLabel('Название группы').fill('Дом');
    await page.getByRole('checkbox', { name: 'Мама' }).check();
    await page.getByRole('button', { name: 'Создать группу' }).click();
    await expect(page.getByRole('heading', { name: 'Дом', exact: true })).toBeVisible();
    await send(page, 'Сюда будут писать датчики');
    await expect(message(page, 'Сюда будут писать датчики')).toHaveAttribute('data-status', 'on-server', { timeout: 30_000 });
  });

  let url = '';
  await test.step('he creates a webhook after the warning and sees its address once', async () => {
    const page = petya.page;
    await openInfo(page);
    const section = page.getByTestId('webhooks');
    await expect(section.getByRole('heading', { name: 'Вебхуки' })).toBeVisible();
    await expect(section).toContainText('Группу, в которой есть вебхук, сервер может читать');
    await expect(page.getByTestId('webhooks-none')).toBeVisible();
    await expectAccessible(page, 'group info with webhooks (empty)');

    await page.getByLabel('Имя вебхука').fill('Мониторинг');
    await page.getByTestId('create-webhook').click();
    const dialog = page.getByRole('dialog');
    await expect(dialog.getByRole('heading', { name: 'Создать вебхук «Мониторинг»?' })).toBeVisible();
    await expect(dialog).toContainText('сервер сможет читать всё, что пишут в этой группе');
    await expectAccessible(page, 'webhook confirmation');
    await page.getByTestId('create-webhook-confirm').click();
    await expect(dialog).toBeHidden({ timeout: 30_000 });

    await expect(page.getByRole('heading', { name: 'Вебхук «Мониторинг» готов' })).toBeFocused();
    url = await page.getByTestId('webhook-url').inputValue();
    expect(url).toMatch(new RegExp(`^${fcd.url}/hooks/fch_[A-Za-z0-9_-]{43}$`));
    await expect(page.getByTestId('webhook-example')).toHaveValue(`curl -d '{"text": "Привет из вебхука"}' ${url}`);
    await expectAccessible(page, 'webhook address shown (light)');
    await page.emulateMedia({ colorScheme: 'dark' });
    await expectAccessible(page, 'webhook address shown (dark)');
    await page.emulateMedia({ colorScheme: 'light' });

    // The webhook is a member of the group, marked as one, and cannot be made its owner.
    const row = memberRow(page, 'Мониторинг');
    await expect(row).toContainText('вебхук');
    await expect(row.getByRole('button', { name: 'Сделать владельцем' })).toHaveCount(0);
    await expect(memberRow(page, 'Мама').getByRole('button', { name: 'Сделать владельцем' })).toBeVisible();
    await expect(page.getByTestId('webhook')).toHaveCount(1);
    await expect(page.getByTestId('webhook')).not.toContainText('Не в группе');

    // The address is not kept: after leaving the screen it is gone.
    await page.getByRole('button', { name: 'Назад' }).click();
    await openInfo(page);
    await expect(page.getByTestId('webhook-issued')).toHaveCount(0);
    await expect(page.getByTestId('webhook')).toContainText('Мониторинг');
    await page.getByRole('button', { name: 'Назад' }).click();
  });

  await test.step('a program posts and everyone in the group reads it', async () => {
    const res = await post(url, JSON.stringify({ text: 'Диск заполнен на 91%' }));
    expect(res.status).toBe(200);
    expect(((await res.json()) as { ok: boolean }).ok).toBe(true);
    expect((await post(url, 'Резервная копия готова', 'text/plain')).status).toBe(200);

    await expect(message(petya.page, 'Диск заполнен на 91%')).toBeVisible({ timeout: 30_000 });
    await expect(message(petya.page, 'Диск заполнен на 91%').getByTestId('message-author')).toHaveText('Мониторинг');
    await openChat(mama.page, 'Дом');
    await expect(message(mama.page, 'Резервная копия готова')).toBeVisible({ timeout: 30_000 });
    await expect(message(mama.page, 'Диск заполнен на 91%').getByTestId('message-author')).toHaveText('Мониторинг');
    // What was said before the webhook is still there for people.
    await expect(message(mama.page, 'Сюда будут писать датчики')).toBeVisible();
  });

  await test.step('a member sees that the group has a webhook; the webhook is nobody to write to', async () => {
    const page = mama.page;
    await openInfo(page);
    await expect(page.getByTestId('webhooks-note')).toContainText('В этой группе есть вебхуки: Мониторинг');
    await expect(page.getByTestId('create-webhook')).toHaveCount(0);
    await expect(page.getByTestId('webhook-new-url')).toHaveCount(0);
    // An administrator of the family may delete any webhook.
    await expect(page.getByTestId('webhook-remove')).toBeVisible();
    await expectAccessible(page, 'group info with a webhook (member)');

    await memberRow(page, 'Мониторинг').getByRole('button').first().click();
    await expect(page.getByTestId('assistant-note')).toContainText('Вебхук. Он пишет в свою группу');
    await expect(page.getByRole('button', { name: 'Написать', exact: true })).toHaveCount(0);
    await page.getByRole('button', { name: 'Назад' }).click();
    await page.getByRole('button', { name: 'Назад' }).click();

    await page.getByRole('button', { name: 'Новый чат' }).click();
    await expect(page.locator('button.person').filter({ hasText: 'Петя' })).toBeVisible();
    await expect(page.locator('button.person').filter({ hasText: 'Мониторинг' })).toHaveCount(0);
    await page.getByRole('button', { name: 'Назад' }).click();
  });

  await test.step('a new address replaces the old one', async () => {
    const page = petya.page;
    await openInfo(page);
    await page.getByTestId('webhook-new-url').click();
    await expect(page.getByRole('heading', { name: 'Вебхук «Мониторинг» готов' })).toBeFocused();
    const fresh = await page.getByTestId('webhook-url').inputValue();
    expect(fresh).not.toBe(url);
    expect((await post(url, 'по старому адресу', 'text/plain')).status).toBe(404);
    expect((await post(fresh, 'по новому адресу', 'text/plain')).status).toBe(200);
    url = fresh;
  });

  await test.step('deleted: the address stops and the webhook leaves the group', async () => {
    const page = petya.page;
    await page.getByTestId('webhook-remove').click();
    const dialog = page.getByRole('dialog');
    await expect(dialog.getByRole('heading', { name: 'Удалить вебхук «Мониторинг»?' })).toBeVisible();
    await page.getByTestId('webhook-remove-confirm').click();
    await expect(dialog).toBeHidden({ timeout: 30_000 });
    await expect(page.getByText('Вебхук удалён')).toBeVisible();
    await expect(page.getByTestId('webhooks-none')).toBeVisible();
    await expect(page.getByTestId('webhook-issued')).toHaveCount(0);
    expect((await post(url, 'никуда', 'text/plain')).status).toBe(404);
    await expect(memberRow(page, 'Мониторинг')).toHaveCount(0, { timeout: 30_000 });

    // Its messages stay, and people go on writing.
    await page.getByRole('button', { name: 'Назад' }).click();
    await expect(message(page, 'по новому адресу')).toBeVisible();
    await send(page, 'Датчики отключил');
    await openChat(mama.page, 'Дом');
    await expect(message(mama.page, 'Датчики отключил')).toBeVisible({ timeout: 30_000 });
  });
});
