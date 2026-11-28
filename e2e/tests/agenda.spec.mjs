// End-to-end UI journeys against `agenda serve` on a sample folder.
import { test, expect } from '@playwright/test';
import fs from 'node:fs';
import path from 'node:path';
import { DIR } from '../playwright.config.mjs';

const CAP = path.resolve('captures');
fs.mkdirSync(CAP, { recursive: true });

async function api(request, method, params = {}) {
  const r = await request.post(`/api/${method}`, { data: params, headers: { 'Content-Type': 'application/json' } });
  const j = await r.json();
  if (!j.ok) throw new Error(j.error);
  return j.result;
}

async function open(page, view) {
  await page.addInitScript((v) => {
    localStorage.setItem('agenda.prefs', JSON.stringify({ view: v, theme: 'light' }));
  }, view);
  await page.goto('/');
  await page.waitForSelector('body[data-ready="1"]');
  await page.waitForTimeout(250);
}

async function shot(page, name) {
  await page.waitForTimeout(350);
  await page.screenshot({ path: path.join(CAP, `capture-${name}.png`) });
}

test.describe('desktop', () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  test('all five views render cleanly', async ({ page }) => {
    const errors = [];
    page.on('pageerror', (e) => errors.push(e.message));
    await open(page, 'week');
    await expect(page.locator('.ev', { hasText: 'Dentist' })).toBeVisible();
    await shot(page, 'semaine');
    await page.click('.segmented [data-view="month"]');
    await expect(page.locator('.month-grid')).toBeVisible();
    await expect(page.locator('.chip', { hasText: 'Concert' })).toBeVisible();
    await shot(page, 'mois');
    await page.click('.segmented [data-view="days3"]');
    await expect(page.locator('.week-box.c3')).toBeVisible();
    await page.click('.segmented [data-view="agenda"]');
    await expect(page.locator('.day-group').first()).toBeVisible();
    await expect(page.getByText('Pay rent')).toBeVisible();
    await shot(page, 'jour');
    await page.click('.segmented [data-view="tasks"]');
    await expect(page.locator('.lane[data-status="doing"] .tcard', { hasText: 'Submit internship report' })).toBeVisible();
    await shot(page, 'taches');
    expect(errors).toEqual([]);
  });

  test('create in natural language with live preview', async ({ page, request }) => {
    await open(page, 'week');
    await page.keyboard.press('n');
    const input = page.locator('.palette input');
    await input.fill('Team meeting tomorrow 3pm-4pm @Room_B #e2e');
    await expect(page.locator('.opt.create')).toContainText('15:00 → 16:00');
    await expect(page.locator('.opt.create')).toContainText('@Room B');
    await shot(page, 'palette');
    await page.keyboard.press('Enter');
    await expect(page.locator('.toast', { hasText: 'Created' })).toBeVisible();
    // own write must not be announced as an external change
    await page.waitForTimeout(1500);
    await expect(page.locator('.toast', { hasText: 'external change' })).toHaveCount(0);
    await expect(page.locator('.ev', { hasText: 'Team meeting' })).toBeVisible();
    const found = await api(request, 'search', { q: 'team meeting' });
    expect(found[0].title).toBe('Team meeting');
    const item = await api(request, 'get', { id: found[0].id });
    expect(item.location).toBe('Room B');
    expect(item.tags).toEqual(['e2e']);
    expect(item.raw).toContain('start: ');
  });

  test('drag to reschedule then undo and redo', async ({ page, request }) => {
    await open(page, 'week');
    const ev = page.locator('.ev', { hasText: 'Dentist' });
    const id = (await api(request, 'search', { q: 'dentist' }))[0].id;
    const before = (await api(request, 'get', { id })).start;
    const box = await ev.boundingBox();
    const hour = await page.evaluate(() => parseFloat(getComputedStyle(document.querySelector('.week-box')).getPropertyValue('--hour')));
    await page.mouse.move(box.x + box.width / 2, box.y + 8);
    await page.mouse.down();
    for (let i = 1; i <= 10; i++) await page.mouse.move(box.x + box.width / 2, box.y + 8 + (i * 2 * hour) / 10);
    await expect(page.locator('.drag-ghost')).toContainText('16:00');
    await page.mouse.up();
    await expect(page.locator('.toast').last()).toContainText('Moved');
    await expect.poll(async () => (await api(request, 'get', { id })).start).toBe(before.replace('14:00', '16:00'));
    await page.locator('.toast button', { hasText: 'Undo' }).last().click();
    await expect.poll(async () => (await api(request, 'get', { id })).start).toBe(before);
    // keyboard shortcuts: redo then undo
    await page.keyboard.press('Control+Shift+Z');
    await expect.poll(async () => (await api(request, 'get', { id })).start).toBe(before.replace('14:00', '16:00'));
    await page.keyboard.press('Control+Z');
    await expect.poll(async () => (await api(request, 'get', { id })).start).toBe(before);
  });

  test('drag empty slot to create an event', async ({ page, request }) => {
    await open(page, 'week');
    const hour = await page.evaluate(() => parseFloat(getComputedStyle(document.querySelector('.week-box')).getPropertyValue('--hour')));
    await page.locator('.week-body').evaluate((b, h) => {
      b.style.scrollBehavior = 'auto';
      b.scrollTop = 13 * h;
    }, hour);
    const col = page.locator('.day-col').nth(7 + 2);
    const box = await col.boundingBox();
    const y0 = box.y + 16 * hour;
    await page.mouse.move(box.x + 30, y0 + 2);
    await page.mouse.down();
    for (let i = 1; i <= 6; i++) await page.mouse.move(box.x + 30, y0 + 2 + (i * 1.5 * hour) / 6);
    await page.mouse.up();
    await expect(page.locator('.sheet')).toBeVisible();
    await expect(page.locator('#ed-st')).toHaveValue('16:00');
    await expect(page.locator('#ed-et')).toHaveValue('17:30');
    await page.fill('#ed-title', 'Selected time slot');
    await page.click('.sheet-foot .btn.primary');
    await expect(page.locator('.ev', { hasText: 'Selected time slot' })).toBeVisible();
    const hit = (await api(request, 'search', { q: 'selected time slot' }))[0];
    expect(hit.when.endsWith('16:00')).toBeTruthy();
  });

  test('switch weeks with keyboard and trackpad (one step per gesture)', async ({ page }) => {
    await open(page, 'week');
    const first = () => page.evaluate(() => +document.querySelectorAll('.week-head .h[data-day]')[7].dataset.day);
    const d0 = await first();
    await page.keyboard.press('ArrowRight');
    await expect.poll(first).toBe(d0 + 7);
    await page.keyboard.press('ArrowLeft');
    await expect.poll(first).toBe(d0);
    await page.mouse.move(800, 500);
    for (let i = 0; i < 30; i++) {
      await page.mouse.wheel(40, 0);
      await page.waitForTimeout(20);
    }
    await page.waitForTimeout(500);
    expect(await first()).toBe(d0 + 7);
  });

  test('search via command palette', async ({ page }) => {
    await open(page, 'week');
    await page.keyboard.press('Control+k');
    await page.locator('.palette input').fill('design review');
    await expect(page.locator('.opt:not(.create)', { hasText: 'Design review' })).toBeVisible();
    await page.keyboard.press('Enter');
    await expect(page.locator('.sheet #ed-title')).toHaveValue('Design review');
  });

  test('dark theme', async ({ page }) => {
    await open(page, 'week');
    await page.click('[data-act="theme"]');
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
    await shot(page, 'sombre');
    await page.click('.segmented [data-view="month"]');
    await shot(page, 'sombre-mois');
    await page.click('[data-act="theme"]');
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
  });

  test('tasks: quick add and checkbox toggle', async ({ page, request }) => {
    await open(page, 'tasks');
    await page.fill('.task-add input', 'Buy stamps tomorrow !high');
    await page.click('.task-add button');
    const card = page.locator('.tcard', { hasText: 'Buy stamps' });
    await expect(card).toBeVisible();
    await expect(card).toContainText('high');
    await card.locator('[data-check]').click();
    await expect(page.locator('.lane[data-status="done"] .tcard', { hasText: 'Buy stamps' })).toBeVisible();
    const t = (await api(request, 'search', { q: 'stamps' }))[0];
    expect(t.status).toBe('done');
  });

  test('live detection of external file writes', async ({ page }) => {
    await open(page, 'tasks');
    fs.writeFileSync(path.join(DIR, 'tasks', 'agent.md'), '---\ntitle: Added by AI agent\nstatus: todo\n---\n');
    await expect(page.locator('.tcard', { hasText: 'Added by AI agent' })).toBeVisible({ timeout: 10000 });
    await expect(page.locator('.toast', { hasText: 'external change' })).toBeVisible();
  });

  test('Syncthing conflict detected and resolved', async ({ page }) => {
    await open(page, 'agenda');
    const conflict = path.join(DIR, 'tasks', 'problem-set.sync-conflict-20260924-101010-ABCDEFG.md');
    fs.writeFileSync(conflict, fs.readFileSync(path.join(DIR, 'tasks', 'problem-set.md'), 'utf8').replace('Probability problem set', 'Probability problem set (phone)'));
    await expect(page.locator('#banner')).toContainText('conflict', { timeout: 10000 });
    await shot(page, 'conflit');
    await page.click('#banner button');
    await expect(page.locator('.conflict')).toContainText('Probability problem set (phone)');
    await page.locator('.conflict [data-keep="conflict"]').click();
    await expect(page.locator('#banner')).toBeHidden();
    expect(fs.existsSync(conflict)).toBeFalsy();
    expect(fs.readFileSync(path.join(DIR, 'tasks', 'problem-set.md'), 'utf8')).toContain('Probability problem set (phone)');
  });
});

test.describe('mobile', () => {
  test.use({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true, deviceScaleFactor: 2 });

  test('mobile views and command palette', async ({ page }) => {
    await open(page, 'agenda');
    await expect(page.locator('.tabbar')).toBeVisible();
    await expect(page.locator('.fab')).toBeVisible();
    await shot(page, 'mobile-jour');
    await expect(page.locator('[data-act="menu"]')).toHaveCount(0);
    await expect(page.locator('.sidebar')).toBeHidden();
    await page.locator('.tabbar [data-view="days3"]').tap();
    await expect(page.locator('.week-box.c3')).toBeVisible();
    await shot(page, 'mobile-3jours');
    await page.locator('.tabbar [data-view="week"]').tap();
    await expect(page.locator('.week-box.c7')).toBeVisible();
    await expect(page.locator('#title')).toHaveText(/^[A-Z][a-z]+( – [A-Z][a-z]+)?/);
    await shot(page, 'mobile-semaine');
    await page.locator('.tabbar [data-view="month"]').tap();
    await expect(page.locator('.month.compact')).toBeVisible();
    await shot(page, 'mobile-mois');
    await page.locator('.tabbar [data-view="tasks"]').tap();
    await shot(page, 'mobile-taches');
    await page.locator('.fab').tap();
    await expect(page.locator('.palette')).toBeVisible();
    await page.locator('.palette input').fill('Yoga every Monday and Thursday at 7am');
    await expect(page.locator('.opt.create')).toContainText('every week on Monday, Thursday');
    await shot(page, 'mobile-palette');
  });

  test('long-press drag on touch', async ({ page, request }) => {
    await open(page, 'days3');
    const id = (await api(request, 'search', { q: 'dentist' }))[0].id;
    const ev0 = await api(request, 'get', { id });
    await page.evaluate((d) => window.agendaApp.go(Math.floor(Date.UTC(+d.slice(0, 4), +d.slice(5, 7) - 1, +d.slice(8, 10)) / 864e5)), ev0.start);
    await page.waitForTimeout(300);
    const ev = page.locator('.ev', { hasText: 'Dentist' });
    await ev.scrollIntoViewIfNeeded();
    const box = await ev.boundingBox();
    const hour = await page.evaluate(() => parseFloat(getComputedStyle(document.querySelector('.week-box')).getPropertyValue('--hour')));
    const cdp = await page.context().newCDPSession(page);
    const x = box.x + box.width / 2;
    const y = box.y + 6;
    const touch = (type, yy) => cdp.send('Input.dispatchTouchEvent', { type, touchPoints: type === 'touchEnd' ? [] : [{ x, y: yy, id: 1 }] });
    await touch('touchStart', y);
    await page.waitForTimeout(600);
    for (let i = 1; i <= 8; i++) {
      await touch('touchMove', y + (i * hour) / 8);
      await page.waitForTimeout(16);
    }
    await touch('touchEnd', y + hour);
    await expect.poll(async () => (await api(request, 'get', { id })).start).toBe(ev0.start.replace('14:00', '15:00'));
    await api(request, 'undo');
  });

  const touchOn = async (page) => {
    const cdp = await page.context().newCDPSession(page);
    const touch = (type, x, y) => cdp.send('Input.dispatchTouchEvent', { type, touchPoints: type === 'touchEnd' ? [] : [{ x, y, id: 1 }] });
    return async (x0, y0, x1, y1, pause = 0) => {
      await touch('touchStart', x0, y0);
      if (pause) await page.waitForTimeout(pause);
      for (let i = 1; i <= 10; i++) {
        await touch('touchMove', x0 + ((x1 - x0) * i) / 10, y0 + ((y1 - y0) * i) / 10);
        await page.waitForTimeout(16);
      }
      await touch('touchEnd', x1, y1);
      await page.waitForTimeout(450);
    };
  };

  test('horizontal swipe changes period', async ({ page }) => {
    await open(page, 'days3');
    const gesture = await touchOn(page);
    const first = () => page.evaluate(() => +document.querySelectorAll('.week-head .h[data-day]')[3].dataset.day);
    const d0 = await first();
    const b = await page.locator('.week-body').boundingBox();
    await gesture(b.x + b.width * 0.85, b.y + 200, b.x + b.width * 0.15, b.y + 200);
    await expect.poll(first).toBe(d0 + 3);
    await gesture(b.x + b.width * 0.15, b.y + 200, b.x + b.width * 0.85, b.y + 200);
    await expect.poll(first).toBe(d0);
  });

  test('scroll after pause on empty slot without creating', async ({ page }) => {
    await open(page, 'days3');
    const gesture = await touchOn(page);
    await page.locator('.week-body').evaluate((el) => (el.scrollTop = 300));
    const b = await page.locator('.week-body').boundingBox();
    const x = await page.evaluate(([x0, w, y]) => {
      for (let f = 0.1; f < 1; f += 0.05) if (!document.elementFromPoint(x0 + w * f, y)?.closest('.ev')) return x0 + w * f;
    }, [b.x, b.width, b.y + 400]);
    await gesture(x, b.y + 400, x, b.y + 100, 650);
    expect(await page.locator('.week-body').evaluate((el) => el.scrollTop)).toBeGreaterThan(450);
    await expect(page.locator('#layer > *')).toHaveCount(0);
    await page.touchscreen.tap(x, b.y + 300);
    await expect(page.locator('.slot-new')).toBeVisible();
    await page.locator('.slot-new').tap();
    await expect(page.locator('.sheet')).toBeVisible();
  });

  test('tasks: status tabs and swipe', async ({ page }) => {
    await open(page, 'tasks');
    const gesture = await touchOn(page);
    const sel = () => page.locator('.lane-tabs [aria-selected="true"]').getAttribute('data-status');
    await expect.poll(sel).toBe('todo');
    const c = await page.locator('.lane[data-status="todo"] .tcard').first().boundingBox();
    await gesture(c.x + c.width * 0.9, c.y + c.height / 2, c.x + 10, c.y + c.height / 2);
    await expect.poll(sel).toBe('doing');
    await expect(page.locator('.lane[data-status="doing"] .tcard', { hasText: 'Submit internship report' })).toBeInViewport();
    await page.locator('.lane-tabs [data-status="done"]').tap();
    await expect.poll(sel).toBe('done');
  });
});

test.describe('mobile landscape', () => {
  test.use({ viewport: { width: 844, height: 390 }, isMobile: true, hasTouch: true, deviceScaleFactor: 2 });

  test('tab bar turns into left rail', async ({ page }) => {
    await open(page, 'week');
    const t = await page.locator('.tabbar').boundingBox();
    expect(t.x).toBe(0);
    expect(t.height).toBeGreaterThan(300);
    expect(t.width).toBeLessThan(120);
    await expect(page.locator('.week-box.c7')).toBeVisible();
    await shot(page, 'paysage-semaine');
  });
});
