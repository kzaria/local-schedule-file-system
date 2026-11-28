// Banc « balayage de la grille horaire » (téléphone 390×844).
// Usage (depuis e2e/) : node bench/balayage.mjs <binaire agenda> [vue=days3|week]
// À chaque image pendant et après un balayage, compare :
//  - l'écart horizontal entre l'en-tête d'un jour et sa colonne (doit rester 0) ;
//  - les sauts verticaux du contenu de la grille (position à l'écran d'une heure fixe) ;
//  - les reconstructions de la grille après la fin du geste.
import { chromium } from '@playwright/test';
import { spawn, execFileSync } from 'node:child_process';
import os from 'node:os';
import path from 'node:path';

const bin = path.resolve(process.argv[2] || '../target/release/agenda');
const VIEW = process.argv[3] || 'days3';
const DIR = path.join(os.tmpdir(), 'agenda-bench-balayage');
const PORT = 8439;
execFileSync('node', ['make-sample.mjs', DIR]);
// cas chargé : la semaine suivante porte beaucoup d'événements « journée entière »
import fs from 'node:fs';
{
  const t = new Date();
  const mon = new Date(t.getFullYear(), t.getMonth(), t.getDate() - ((t.getDay() + 6) % 7) + 7);
  const d = (k) => { const x = new Date(mon.getFullYear(), mon.getMonth(), mon.getDate() + k); return `${x.getFullYear()}-${String(x.getMonth() + 1).padStart(2, '0')}-${String(x.getDate()).padStart(2, '0')}`; };
  for (let i = 0; i < 6; i++) {
    const f = path.join(DIR, 'events', d(i % 3).slice(0, 7), `jour-${i}.md`);
    fs.mkdirSync(path.dirname(f), { recursive: true });
    fs.writeFileSync(f, `---\ntitle: Devoir ${i}\nstart: ${d(i % 3)}\nend: ${d((i % 3) + 1)}\ncalendar: cours\n---\n`);
  }
}
const srv = spawn(bin, ['--dir', DIR, 'serve', '--addr', `127.0.0.1:${PORT}`], {
  env: { ...process.env, TZ: 'Europe/Paris', XDG_STATE_HOME: path.join(os.tmpdir(), 'agenda-bench-state2') },
  stdio: 'ignore',
});
await new Promise((r) => setTimeout(r, 600));
const browser = await chromium.launch();
const ctx = await browser.newContext({ viewport: { width: 390, height: 844 }, isMobile: process.env.MOBILE !== '0', hasTouch: true, deviceScaleFactor: 2, locale: 'fr-FR', timezoneId: 'Europe/Paris' });
const page = await ctx.newPage();
const cdp = await ctx.newCDPSession(page);
await page.goto(`http://127.0.0.1:${PORT}/`);
await page.evaluate((v) => localStorage.setItem('agenda.prefs', JSON.stringify({ view: v, theme: 'dark' })), VIEW);
await page.goto(`http://127.0.0.1:${PORT}/`);
await page.waitForSelector('body[data-ready="1"]');
await page.waitForTimeout(500);
await page.evaluate(() => {
  const S = (window.__s = { frames: [], renders: 0 });
  new MutationObserver(() => S.renders++).observe(document.querySelector('#view'), { childList: true });
  const f = () => {
    const body = document.querySelector('.week-body');
    const vis = document.querySelector('.week-head .vp').getBoundingClientRect();
    let dx = 0;
    for (const hd of document.querySelectorAll('.week-head .h[data-day]')) {
      const r = hd.getBoundingClientRect();
      if (r.right < vis.left || r.left > vis.right) continue;
      const col = document.querySelector(`.day-col[data-day="${hd.dataset.day}"]`);
      if (col) dx = Math.max(dx, Math.abs(col.getBoundingClientRect().left - r.left));
    }
    // position à l'écran de 12:00 dans la grille
    const noon = body ? body.getBoundingClientRect().top - body.scrollTop + 12 * parseFloat(getComputedStyle(document.querySelector('.week-box')).getPropertyValue('--hour')) : 0;
    const sl = Math.max(...[...document.querySelectorAll('.week-box .vp, .week-body')].map((v) => Math.abs(v.scrollLeft)));
    S.frames.push({ t: performance.now(), dx, noon, sl, renders: S.renders });
    requestAnimationFrame(f);
  };
  requestAnimationFrame(f);
});
const touch = (type, x, y) => cdp.send('Input.dispatchTouchEvent', { type, touchPoints: type === 'touchEnd' ? [] : [{ x, y, id: 1 }] });
const out = {};
for (const [name, from, to] of [['vers_droite_page_precedente', 60, 330], ['vers_gauche_page_suivante', 330, 60], ['vers_gauche_2', 330, 60], ['vers_gauche_3', 330, 60], ['vers_droite_2', 60, 330]]) {
  await page.evaluate(() => (window.__s.frames = []));
  const y = 500;
  await touch('touchStart', from, y);
  for (let i = 1; i <= 15; i++) {
    await touch('touchMove', from + ((to - from) * i) / 15, y + (i % 3) - 1);
    await page.waitForTimeout(16);
  }
  await touch('touchEnd', to, y);
  await page.waitForTimeout(900);
  const fr = await page.evaluate(() => window.__s.frames);
  const noon0 = fr[0].noon;
  out[name] = {
    ecart_entete_max_px: Math.round(Math.max(...fr.map((f) => f.dx))),
    deplacement_vertical_total_px: Math.round(Math.max(...fr.map((f) => Math.abs(f.noon - noon0)))),
    saut_vertical_max_par_image_px: Math.round(Math.max(...fr.slice(1).map((f, i) => Math.abs(f.noon - fr[i].noon)))),
    defilement_horizontal_parasite_px: Math.max(...fr.map((f) => f.sl)),
    reconstructions: fr[fr.length - 1].renders - fr[0].renders,
  };
}
console.log(JSON.stringify(out, null, 1));
await browser.close();
srv.kill();
