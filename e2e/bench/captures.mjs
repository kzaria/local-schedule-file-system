// Captures rapides de toutes les vues (téléphone portrait/paysage, bureau) + erreurs JS.
// Usage (depuis e2e/) : node bench/captures.mjs <binaire> <dossier de sortie>
import { chromium } from '@playwright/test';
import { spawn, execFileSync } from 'node:child_process';
import os from 'node:os';
import path from 'node:path';
import fs from 'node:fs';

const bin = path.resolve(process.argv[2] || '../target/release/agenda');
const out = path.resolve(process.argv[3] || 'captures-dev');
fs.mkdirSync(out, { recursive: true });
const DIR = path.join(os.tmpdir(), 'agenda-captures');
const PORT = 8438;
execFileSync('node', ['make-sample.mjs', DIR]);
const srv = spawn(bin, ['--dir', DIR, 'serve', '--addr', `127.0.0.1:${PORT}`], { env: { ...process.env, TZ: 'Europe/Paris', XDG_STATE_HOME: path.join(os.tmpdir(), 'agenda-cap-state') }, stdio: 'ignore' });
await new Promise((r) => setTimeout(r, 600));
const browser = await chromium.launch();
const errors = [];
const sizes = [
  ['tel', { viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true, deviceScaleFactor: 2 }],
  ['paysage', { viewport: { width: 844, height: 390 }, isMobile: true, hasTouch: true, deviceScaleFactor: 2 }],
  ['bureau', { viewport: { width: 1440, height: 900 } }],
];
const theme = process.env.THEME || 'dark';
for (const [name, opts] of sizes) {
  const ctx = await browser.newContext({ ...opts, locale: 'fr-FR', timezoneId: 'Europe/Paris' });
  const page = await ctx.newPage();
  page.on('pageerror', (e) => errors.push(`${name}: ${e.message}`));
  page.on('console', (m) => m.type() === 'error' && errors.push(`${name} console: ${m.text()}`));
  for (const v of ['agenda', 'days3', 'week', 'month', 'tasks']) {
    await page.goto(`http://127.0.0.1:${PORT}/`);
    await page.evaluate(([v, t]) => localStorage.setItem('agenda.prefs', JSON.stringify({ view: v, theme: t })), [v, theme]);
    await page.goto(`http://127.0.0.1:${PORT}/`);
    await page.waitForSelector('body[data-ready="1"]');
    await page.waitForTimeout(500);
    await page.screenshot({ path: path.join(out, `${name}-${v}.png`) });
  }
  await ctx.close();
}
console.log(errors.length ? errors.join('\n') : 'aucune erreur JS');
await browser.close();
srv.kill();
