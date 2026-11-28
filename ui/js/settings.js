// Réglages, résolution des conflits, accueil (choix du dossier), import/export.
import { $, esc, icon, h, todayN, ds } from './util.js';
import { testNotification } from './notify.js';

const ACCENTS = [['violet', '#6d5dfc'], ['bleu', '#2f7cf6'], ['vert', '#14a37f'], ['orange', '#ee7a2f'], ['rose', '#e0467c'], ['graphite', '#5b6477']];
const android = () => window.AgendaAndroid;

function dialog(title, bodyHtml, footHtml = '') {
  const el = h(`<div class="overlay" role="dialog" aria-modal="true"><div class="dialog">
    <div class="dialog-head"><h2>${esc(title)}</h2><span style="flex:1"></span><button class="btn ghost icon" data-x aria-label="Close">${icon('x')}</button></div>
    <div class="dialog-body">${bodyHtml}</div>${footHtml ? `<div class="dialog-foot">${footHtml}</div>` : ''}</div></div>`);
  const close = () => {
    el.remove();
    document.removeEventListener('keydown', key, true);
  };
  const key = (e) => {
    if (e.key === 'Escape') {
      e.stopPropagation();
      close();
    }
  };
  document.addEventListener('keydown', key, true);
  el.addEventListener('pointerdown', (e) => {
    if (e.target === el) close();
  });
  el.querySelector('[data-x]').onclick = close;
  $('#layer').append(el);
  return { el, close };
}

// ------------------------------------------------------------ réglages
export function openSettings(app) {
  const S = app.state;
  const hi = S.hostInfo || {};
  const p = app.prefs;
  const theme = p.theme || 'auto';
  const subs = S.calendars.filter((c) => c.readonly);
  const own = S.calendars.filter((c) => !c.readonly);
  const folderHtml = hi.host === 'serve'
    ? `<p class="note">Served by <code>agenda serve</code> from <b>${esc(S.info?.path || '')}</b>.</p>`
    : `<div class="field-row"><code style="flex:1;overflow-wrap:anywhere">${esc(S.info?.path || '—')}</code><button class="btn" data-folder>${icon('folder')}Change…</button></div>
       ${android() ? `<p class="note">All files access: <b>${android().hasStorageAccess() ? 'granted' : 'not granted'}</b> <button class="btn" data-perm style="margin-left:6px">Android settings</button></p>` : ''}`;
  const { el, close } = dialog('Settings', `
    <section class="set-group"><h3>Appearance</h3>
      <div class="field-row" style="gap:14px"><div class="segmented" id="set-theme">${[['auto', 'Auto'], ['light', 'Light'], ['dark', 'Dark']].map(([k, l]) => `<button data-v="${k}" aria-pressed="${theme === k}">${l}</button>`).join('')}</div>
      <div class="swatches" id="set-accent">${ACCENTS.map(([k, c]) => `<button data-v="${k}" style="--c:${c}" aria-label="${k}" aria-pressed="${(p.accent || 'violet') === k}"></button>`).join('')}</div></div></section>
    <section class="set-group"><h3>Agenda folder</h3>${folderHtml}</section>
    <section class="set-group"><h3>Calendars</h3><div class="list-edit" id="set-cals">
      ${own.map((c) => `<div class="item"><input type="color" value="${esc(c.color)}" data-cal="${esc(c.name)}" aria-label="Color for ${esc(c.title)}"><span style="flex:1">${esc(c.title)} <small class="note">${c.count} item(s)</small></span>${showToggle(app, c)}</div>`).join('')}
      </div><form class="field-row" id="set-newcal" style="margin-top:8px"><input class="input grow" name="n" placeholder="New calendar (e.g. Work)"><input type="color" name="c" value="#2f7cf6" aria-label="Color"><button class="btn">Add</button></form></section>
    <section class="set-group"><h3>Subscriptions (read-only)</h3><div class="list-edit">
      ${subs.map((c) => `<div class="item"><i class="swatch" style="width:12px;height:12px;border-radius:4px;background:${esc(c.color)}"></i><span style="flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis">${esc(c.title)} <small class="note">${esc(c.url || '')}</small></span>${showToggle(app, c)}</div>`).join('') || '<p class="note" style="margin:0">None. Add an .ics calendar URL (webcal://… or https://…).</p>'}
      </div><form class="field-row" id="set-newsub" style="margin-top:8px"><input class="input" name="n" placeholder="Name" style="width:120px"><input class="input grow" name="u" placeholder="https://… or webcal://…"><button class="btn">Subscribe</button></form>
      ${subs.length ? `<button class="btn" data-subs style="margin-top:8px">${icon('refresh')}Refresh now</button>` : ''}</section>
    <section class="set-group"><h3>Reminders</h3><p class="note" style="margin:0 0 8px">${esc(reminderText(app))}</p><button class="btn" data-test>${icon('bell')}Test notification</button></section>
    <section class="set-group"><h3>iCalendar import / export</h3><div class="field-row"><button class="btn" data-import>${icon('upload')}Import .ics</button><button class="btn" data-export>${icon('download')}Export .ics</button></div>
      ${hi.host === 'serve' ? `<p class="note">Feed URL for another calendar app: <code>${esc(location.origin)}/agenda.ics</code></p>` : ''}</section>
    <section class="set-group"><h3>About</h3><p class="note" style="margin:0">Agenda ${esc(hi.version || '')} · timezone ${esc(S.info?.timezone || '')} · ${S.info?.events ?? 0} events, ${S.info?.tasks ?? 0} tasks<br>
      Your data is stored as plain Markdown files: nothing is sent anywhere. <a href="#" data-keys>Keyboard shortcuts</a></p></section>`);

  el.querySelector('#set-theme').onclick = (e) => {
    const b = e.target.closest('[data-v]');
    if (!b) return;
    app.prefs.theme = b.dataset.v;
    app.savePrefs();
    app.applyTheme();
    el.querySelectorAll('#set-theme button').forEach((x) => x.setAttribute('aria-pressed', x === b));
  };
  el.querySelector('#set-accent').onclick = (e) => {
    const b = e.target.closest('[data-v]');
    if (!b) return;
    app.prefs.accent = b.dataset.v;
    app.savePrefs();
    app.applyTheme();
    el.querySelectorAll('#set-accent button').forEach((x) => x.setAttribute('aria-pressed', x === b));
  };
  el.querySelectorAll('[data-show]').forEach((inp) => {
    inp.onchange = () => {
      const set = new Set(app.prefs.hiddenCals || []);
      inp.checked ? set.delete(inp.dataset.show) : set.add(inp.dataset.show);
      app.prefs.hiddenCals = [...set];
      app.savePrefs();
      app.applyCalendarFilter();
    };
  });
  el.querySelectorAll('#set-cals input[type=color]').forEach((inp) => {
    inp.onchange = () => app.act('calendar_save', { name: inp.dataset.cal, fields: { color: inp.value } }, 'Color updated');
  });
  el.querySelector('#set-newcal').onsubmit = async (e) => {
    e.preventDefault();
    const f = e.target;
    const n = f.n.value.trim();
    if (!n) return;
    await app.act('calendar_save', { name: n, fields: { title: n, color: f.c.value } }, `Created calendar "${n}"`).catch(() => {});
    close();
    openSettings(app);
  };
  el.querySelector('#set-newsub').onsubmit = async (e) => {
    e.preventDefault();
    const f = e.target;
    const n = f.n.value.trim();
    const u = f.u.value.trim();
    if (!n || !/^(https?|webcal):\/\//.test(u)) return app.error('Name and URL (https:// or webcal://) are required');
    try {
      await app.act('calendar_save', { name: n, fields: { title: n, url: u } }, false);
      await updateSubscriptions(app);
      close();
      openSettings(app);
    } catch (err) {}
  };
  el.querySelector('[data-subs]')?.addEventListener('click', () => updateSubscriptions(app));
  el.querySelector('[data-test]').onclick = () => testNotification(app);
  el.querySelector('[data-import]').onclick = () => importIcs(app);
  el.querySelector('[data-export]').onclick = () => exportIcs(app);
  el.querySelector('[data-keys]').onclick = (e) => {
    e.preventDefault();
    close();
    showShortcuts(app);
  };
  el.querySelector('[data-folder]')?.addEventListener('click', () => {
    close();
    chooseFolder(app);
  });
  el.querySelector('[data-perm]')?.addEventListener('click', () => android().requestStorageAccess());
}

/** Interrupteur « afficher » d'un calendrier (masquage local, propre à cet appareil). */
function showToggle(app, c) {
  const on = !(app.prefs.hiddenCals || []).includes(c.name);
  return `<label class="toggle" title="Show in calendar"><input type="checkbox" data-show="${esc(c.name)}" ${on ? 'checked' : ''} aria-label="Show ${esc(c.title)}"></label>`;
}

function reminderText(app) {
  const n = window.__TAURI__?.notification;
  if (app.host.android) return 'Reminders are scheduled in Android for the next 7 days and fire even when the app is closed. Open the app occasionally to schedule newly synced items.';
  if (n) return 'System notifications while the app is open. For background reminders when closed, run the `agenda remind` service.';
  return 'Browser notifications while this tab is open; otherwise run `agenda remind` (notify-send, ntfy…).';
}

// ------------------------------------------------------------ conflicts
export async function openConflicts(app) {
  let list;
  try {
    list = await app.call('conflicts');
  } catch (e) {
    return app.error(e);
  }
  const body = list.length
    ? list.map((c, i) => `<div class="conflict" data-i="${i}"><div><b>${esc(c.title || c.original)}</b> <span class="pill">${c.source === 'syncthing' ? 'Syncthing' : 'concurrent edit'}</span><br><small class="note">${esc(c.path)}</small></div>
      ${c.fields.length ? `<table><tr><th>Field</th><th>Current version</th><th>Other version</th></tr>${c.fields.map((f) => `<tr><td>${esc(f.field)}</td>
        <td><label><input type="radio" name="c${i}-${esc(f.field)}" value="original" checked> ${esc(show(f.original))}</label></td>
        <td><label><input type="radio" name="c${i}-${esc(f.field)}" value="conflict"> ${esc(show(f.conflict))}</label></td></tr>`).join('')}</table>` : '<p class="note" style="margin:0">Identical content: the copy can be removed safely.</p>'}
      <div class="field-row"><button class="btn primary" data-apply>Apply selection</button><button class="btn" data-keep="conflict">Keep other version</button></div></div>`).join('')
    : '<p class="note">No conflicts: everything is in sync.</p>';
  const { el, close } = dialog('Sync conflicts', `<p class="note" style="margin:0">Two devices edited the same item. Pick field by field; the discarded version is moved to <code>.trash/</code>.</p>${body}`);
  el.addEventListener('click', async (e) => {
    const box = e.target.closest('.conflict');
    if (!box) return;
    const c = list[+box.dataset.i];
    let keep = null;
    if (e.target.closest('[data-keep]')) keep = 'conflict';
    else if (e.target.closest('[data-apply]')) {
      keep = {};
      for (const f of c.fields) keep[f.field] = box.querySelector(`input[name="c${box.dataset.i}-${CSS.escape(f.field)}"]:checked`)?.value || 'original';
      if (Object.values(keep).every((v) => v === 'original')) keep = 'original';
    }
    if (!keep) return;
    try {
      await app.act('conflict_resolve', { path: c.path, keep }, 'Conflict resolved');
      const n = (await app.call('info')).conflicts;
      app.showConflicts(n);
      close();
      if (n) openConflicts(app);
    } catch (err) {}
  });
}

const show = (v) => (v === null || v === undefined ? '∅' : String(v).length > 140 ? String(v).slice(0, 140) + '…' : String(v));

// ------------------------------------------------------------ import / export / subscriptions
export function importIcs(app) {
  const inp = h('<input type="file" accept=".ics,text/calendar" hidden>');
  document.body.append(inp);
  inp.onchange = async () => {
    const f = inp.files[0];
    inp.remove();
    if (!f) return;
    const text = await f.text();
    try {
      const r = await app.act('ics_import', { text }, false);
      app.toast(`Imported ${r.created} item(s)${r.skipped ? `, ${r.skipped} already present` : ''}`, { undo: r.created > 0 });
    } catch (e) {}
  };
  inp.click();
}

export async function exportIcs(app) {
  try {
    const text = await app.call('ics_export', {});
    const name = `agenda-${ds(todayN())}.ics`;
    if (app.host.tauri) {
      const path = await app.call('save_file', { name, text });
      if (path) app.toast(`Exported: ${path}`);
      return;
    }
    const url = URL.createObjectURL(new Blob([text], { type: 'text/calendar' }));
    const a = h(`<a href="${url}" download="${name}"></a>`);
    document.body.append(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 5000);
  } catch (e) {
    app.error(e);
  }
}

export async function updateSubscriptions(app) {
  app.toast('Refreshing subscriptions…');
  try {
    const r = await app.mutate('sub_update');
    const ok = r.filter((x) => !x.error);
    const ko = r.filter((x) => x.error);
    await app.refresh();
    if (ko.length) app.toast(`${ko[0].name}: ${ko[0].error}`, { error: true });
    else app.toast(`${ok.length} subscription(s) updated`);
  } catch (e) {
    app.error(e);
  }
}

export function showShortcuts() {
  dialog('Shortcuts & syntax', `
    <section class="set-group"><h3>Keyboard</h3><table style="width:100%;font-size:13px;border-collapse:collapse">
      ${[['N', 'new item (natural language)'], ['Ctrl K or /', 'search, create, commands'], ['T', 'today'], ['← → or J K', 'previous / next period'], ['P 3 W M X', 'Schedule, 3 days, Week, Month, Tasks'], ['Ctrl Z / Ctrl ⇧ Z', 'undo / redo'], ['Tab (palette)', 'event ⇄ task'], ['Ctrl Enter (editor)', 'save']]
        .map(([k, d]) => `<tr><td style="padding:5px 0"><span class="kbd">${k}</span></td><td>${d}</td></tr>`).join('')}</table></section>
    <section class="set-group"><h3>Natural language (EN &amp; FR)</h3><p class="note" style="margin:0;line-height:1.8">
      "Dentist Friday 2pm-3pm @Clinic #health"<br>"Gym every Tuesday 6:30pm for 1h30"<br>"Submit report tomorrow !high ~45m"<br>
      "Vacation Oct 20 to Oct 24" · "Club first Tuesday of the month 8pm" · "Rent every 5th of the month"<br>
      <b>@</b>location · <b>#</b>tag · <b>!</b>high/low · <b>+</b>calendar · <b>~</b>estimate · "remind 15m" · "until Dec 19" · "5 times"</p></section>
    <section class="set-group"><h3>Mouse &amp; touch</h3><p class="note" style="margin:0">Drag an event to move it, drag its bottom edge to resize, drag on an empty slot to create. On touch: long-press an event to drag; tap an empty slot for "+ New". Swipe left/right to switch periods (or columns in Tasks); long-press a task and drop it on a status tab to change its status.</p></section>`);
}

// ------------------------------------------------------------ folder
async function openPath(app, path, create) {
  try {
    await app.call('open', { path, create });
    await app.opened();
    app.toast(`Opened folder: ${path}`);
    return true;
  } catch (e) {
    app.error(e);
    return false;
  }
}

function pickFolderAndroid() {
  return new Promise((resolve) => {
    window.__agendaPickedFolder = (r) => {
      delete window.__agendaPickedFolder;
      resolve(r);
    };
    try {
      android().pickFolder();
    } catch (e) {
      delete window.__agendaPickedFolder;
      resolve(undefined);
    }
  });
}

export async function chooseFolder(app) {
  if (app.host.android) {
    const a = android();
    if (a && typeof a.pickFolder === 'function') {
      const r = await pickFolderAndroid();
      if (r === undefined || (r && r.error)) {
        if (r && r.error) app.error(r.error);
        return renderOnboarding(app, $('#view'), true);
      }
      if (!r) return;
      const path = r.path;
      try {
        await app.call('open', { path, create: false });
        await app.opened();
        app.toast(`Opened folder: ${path}`);
      } catch (e) {
        const ok = await app.choose('Initialize agenda folder?', `${e.message}`, [{ label: 'Create agenda here', value: true, primary: true }]);
        if (ok) await openPath(app, path, true);
      }
      return;
    }
    return renderOnboarding(app, $('#view'), true);
  }
  if (!app.host.tauri) return renderOnboarding(app, $('#view'), true);
  try {
    const path = await app.call('pick_folder');
    if (!path) return;
    try {
      await app.call('open', { path, create: false });
      await app.opened();
    } catch (e) {
      const ok = await app.choose('Initialize agenda folder?', `${e.message}`, [{ label: 'Create agenda here', value: true, primary: true }]);
      if (ok) await openPath(app, path, true);
    }
  } catch (e) {
    app.error(e);
  }
}

export function renderOnboarding(app, el, again = false) {
  const hi = app.state.hostInfo || {};
  const a = android();
  const ext = a ? a.externalStorage() : '/storage/emulated/0';
  const suggestions = a ? [`${ext}/Sync/agenda`, `${ext}/Syncthing/agenda`, `${ext}/Documents/agenda`, `${ext}/agenda`] : [];
  const desktop = app.host.tauri && !a;
  el.innerHTML = `<div class="onboard"><div class="onboard-card">
    <img src="icon.png" alt="">
    <h1>${again ? 'Switch folder' : 'Welcome'}</h1>
    <p>Your agenda is a plain folder of Markdown files synced however you like (Syncthing, Git…). Choose an existing folder or create a new one.</p>
    ${a && !a.hasStorageAccess() ? `<div class="warn-box">To read your Syncthing folder, Agenda needs access to all files.<br><button class="btn primary" data-perm style="margin-top:8px">Grant access</button></div>` : ''}
    ${desktop ? `<button class="btn primary" data-pick>${icon('folder')}Choose folder…</button>` : `
      ${a && typeof a.pickFolder === 'function' ? `<button class="btn primary" data-browse style="margin-bottom:10px">${icon('folder')}Browse folders…</button>` : ''}
      <div class="field"><label for="ob-path">Folder path</label><input id="ob-path" class="input" value="${esc(hi.dir || suggestions[0] || '')}" placeholder="/path/to/agenda" autocapitalize="off" spellcheck="false">
      <div class="suggest">${suggestions.map((s) => `<button data-s="${esc(s)}">${esc(s)}</button>`).join('')}</div></div>
      <div class="field-row" style="justify-content:center"><button class="btn ${a && typeof a.pickFolder === 'function' ? '' : 'primary'}" data-open>Open</button><button class="btn" data-create>Create agenda here</button></div>`}
    ${again ? '<button class="btn ghost" data-cancel>Cancel</button>' : ''}
  </div></div>`;
  el.querySelector('[data-pick]')?.addEventListener('click', () => chooseFolder(app));
  el.querySelector('[data-browse]')?.addEventListener('click', () => chooseFolder(app));
  el.querySelector('[data-perm]')?.addEventListener('click', () => {
    window.__agendaResumed = () => {
      if (a.hasStorageAccess()) {
        delete window.__agendaResumed;
        renderOnboarding(app, el, again);
      }
    };
    a.requestStorageAccess();
  });
  el.querySelectorAll('[data-s]').forEach((b) => (b.onclick = () => (el.querySelector('#ob-path').value = b.dataset.s)));
  el.querySelector('[data-open]')?.addEventListener('click', () => openPath(app, el.querySelector('#ob-path').value.trim(), false));
  el.querySelector('[data-create]')?.addEventListener('click', () => openPath(app, el.querySelector('#ob-path').value.trim(), true));
  el.querySelector('[data-cancel]')?.addEventListener('click', () => app.render());
}
