// Banc de fluidité au doigt (téléphone 390×844, processeur ralenti ×4).
// Usage (depuis e2e/) : node bench/fluidite.mjs <binaire agenda> [vue3jours=days3]
// Mesure :
//  1. défilement vertical qui démarre après une courte pause du doigt (400 ms) ;
//  2. défilement vertical immédiat ;
//  3. balayage horizontal sur une carte de tâche (change-t-on de colonne ?) ;
//  4. balayage horizontal dans la vue 3 jours (change-t-on de période ?) ;
//  5. images lentes (> 25 ms) pendant un défilement synthétique (vue 3 jours, liste) ;
//  6. part de la grille visible où un doigt posé tombe sur un écouteur tactile bloquant
//     (non passif) : là, le début du défilement attend le fil principal.
import { chromium } from '@playwright/test';
import { spawn, execFileSync } from 'node:child_process';
import os from 'node:os';
import path from 'node:path';

const bin = path.resolve(process.argv[2] || '../target/release/agenda');
const VIEW3 = process.argv[3] || 'days3';
const DIR = path.join(os.tmpdir(), 'agenda-bench-fluidite');
const PORT = 8437;
execFileSync('node', ['make-sample.mjs', DIR]);
const srv = spawn(bin, ['--dir', DIR, 'serve', '--addr', `127.0.0.1:${PORT}`], {
  env: { ...process.env, TZ: 'Europe/Paris', XDG_STATE_HOME: path.join(os.tmpdir(), 'agenda-bench-state') },
  stdio: 'ignore',
});
await new Promise((r) => setTimeout(r, 600));

const browser = await chromium.launch();
const ctx = await browser.newContext({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true, deviceScaleFactor: 2, locale: 'fr-FR', timezoneId: 'Europe/Paris' });
await ctx.addInitScript(() => {
  window.__blocking = new WeakSet();
  const orig = EventTarget.prototype.addEventListener;
  EventTarget.prototype.addEventListener = function (type, fn, opts) {
    if ((type === 'touchmove' || type === 'touchstart') && !(opts && opts.passive)) window.__blocking.add(this);
    return orig.call(this, type, fn, opts);
  };
});
const page = await ctx.newPage();
const cdp = await ctx.newCDPSession(page);
const res = {};

async function open(view) {
  await page.evaluate((v) => localStorage.setItem('agenda.prefs', JSON.stringify({ view: v, theme: 'dark' })), view).catch(() => {});
  await page.goto(`http://127.0.0.1:${PORT}/`);
  await page.evaluate((v) => localStorage.setItem('agenda.prefs', JSON.stringify({ view: v, theme: 'dark' })), view);
  await page.goto(`http://127.0.0.1:${PORT}/`);
  await page.waitForSelector('body[data-ready="1"]');
  await page.waitForTimeout(400);
}
const touch = (type, x, y) => cdp.send('Input.dispatchTouchEvent', { type, touchPoints: type === 'touchEnd' ? [] : [{ x, y, id: 1 }] });
async function gesture(x0, y0, x1, y1, pause = 0, steps = 12) {
  await touch('touchStart', x0, y0);
  if (pause) await page.waitForTimeout(pause);
  for (let i = 1; i <= steps; i++) {
    await touch('touchMove', x0 + ((x1 - x0) * i) / steps, y0 + ((y1 - y0) * i) / steps);
    await page.waitForTimeout(16);
  }
  await touch('touchEnd', x1, y1);
  await page.waitForTimeout(500);
}
const scrollTop = (sel) => page.evaluate((s) => document.querySelector(s)?.scrollTop ?? -1, sel);
const closeLayers = () => page.evaluate(() => { document.querySelector('#layer').innerHTML = ''; });

// 1 et 2 : défilement vertical dans la vue 3 jours, doigt posé au milieu de la grille
await open(VIEW3);
const body = await page.locator('.week-body').boundingBox();
for (const [name, pause] of [['vertical_apres_pause_zone_vide', 600], ['vertical_immediat', 0]]) {
  let ok = 0;
  for (let k = 0; k < 4; k++) {
    await page.evaluate(() => { const b = document.querySelector('.week-body'); b.style.scrollBehavior = 'auto'; b.scrollTop = 400; });
    const before = await scrollTop('.week-body');
    // point de départ sur une case vide (pas sur un événement)
    const x = await page.evaluate(([x0, w, y, k]) => {
      for (let i = 0; i < 20; i++) {
        const x = x0 + w * (((0.3 + 0.15 * k + i * 0.037) % 0.9) + 0.05);
        const t = document.elementFromPoint(x, y);
        if (t && !t.closest('.ev') && t.closest('.week-body')) return x;
      }
      return x0 + w / 2;
    }, [body.x, body.width, body.y + 420, k]);
    await gesture(x, body.y + 420, x, body.y + 120, pause);
    const moved = (await scrollTop('.week-body')) - before;
    const layer = await page.evaluate(() => document.querySelector('#layer').children.length);
    if (moved > 120 && !layer) ok++;
    await closeLayers();
  }
  res[name] = `${ok}/4`;
}

// 4 : balayage horizontal dans la vue 3 jours
{
  let ok = 0;
  for (let k = 0; k < 4; k++) {
    const before = await page.evaluate(() => document.querySelector('.week-head [data-day]')?.dataset.day);
    const y = body.y + 200 + k * 60;
    await gesture(body.x + body.width * 0.85, y, body.x + body.width * 0.15, y, 0, 10);
    await page.waitForTimeout(400);
    const after = await page.evaluate(() => document.querySelector('.week-head [data-day]')?.dataset.day);
    if (after !== before) ok++;
    await closeLayers();
  }
  res.balayage_3jours = `${ok}/4`;
}

// 3 : balayage horizontal sur une carte de tâche
await open('tasks');
{
  let ok = 0;
  for (let k = 0; k < 4; k++) {
    await open('tasks');
    const lane = () => page.evaluate(() => document.elementFromPoint(innerWidth / 2, innerHeight / 2)?.closest('.lane')?.dataset.status || null);
    const before = await lane();
    const card = page.locator('.lane[data-status="todo"] .tcard').first();
    const b = await card.boundingBox();
    if (!b) continue;
    const y = b.y + b.height / 2;
    await gesture(b.x + b.width * 0.9, y, b.x + b.width * 0.05 - 60, y, 0, 10);
    await page.waitForTimeout(500);
    const after = await lane();
    if (after && after !== before) ok++;
    await closeLayers();
  }
  res.balayage_carte_tache = `${ok}/4`;
}

// 5 : images lentes pendant un défilement synthétique, processeur ralenti ×4
async function jank(view, sel) {
  await open(view);
  await cdp.send('Emulation.setCPUThrottlingRate', { rate: 4 });
  const b = await page.locator(sel).boundingBox();
  await page.evaluate(() => {
    window.__frames = [];
    let last = performance.now();
    const f = (t) => { window.__frames.push(t - last); last = t; if (window.__frames.length < 2000) requestAnimationFrame(f); };
    requestAnimationFrame(f);
  });
  for (let i = 0; i < 3; i++) {
    await cdp.send('Input.synthesizeScrollGesture', { x: Math.round(b.x + b.width / 2), y: Math.round(b.y + b.height * 0.7), yDistance: -500, speed: 1200, gestureSourceType: 'touch', repeatCount: 1 });
    await cdp.send('Input.synthesizeScrollGesture', { x: Math.round(b.x + b.width / 2), y: Math.round(b.y + b.height * 0.3), yDistance: 500, speed: 1200, gestureSourceType: 'touch', repeatCount: 1 });
  }
  const fr = await page.evaluate(() => window.__frames.slice(2));
  await cdp.send('Emulation.setCPUThrottlingRate', { rate: 1 });
  fr.sort((a, b) => a - b);
  const slow = fr.filter((d) => d > 25).length;
  return { images: fr.length, lentes: slow, p95_ms: +fr[Math.floor(fr.length * 0.95)].toFixed(1) };
}
res.defilement_3jours = await jank(VIEW3, '.week-body');
res.defilement_liste = await jank('agenda', '.agenda');

// 6 : écouteurs bloquants
await open(VIEW3);
res.surface_bloquante_3jours = await page.evaluate(() => {
  const r = document.querySelector('.week-body').getBoundingClientRect();
  let hit = 0;
  let n = 0;
  for (let x = r.left + 4; x < r.right; x += 9) {
    for (let y = r.top + 4; y < r.bottom; y += 9) {
      n++;
      for (let el = document.elementFromPoint(x, y); el; el = el.parentElement) {
        if (window.__blocking.has(el)) {
          hit++;
          break;
        }
      }
    }
  }
  return `${Math.round((100 * hit) / n)} %`;
});

console.log(JSON.stringify(res, null, 1));
await browser.close();
srv.kill();
