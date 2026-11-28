// Point d'entrée de l'interface.
import { call, host, ApiError } from './api.js';
import { $, $$, esc, icon, todayN, weekStart, monthStart, addMonths, ymd, ds, dayOf, mins, MONTHS, MONTHS_SHORT, isNarrow, cap, h, nowMin } from './util.js';
import { renderMonth } from './views/month.js';
import { renderWeek, firstDay, colsOf } from './views/week.js';
import { renderAgenda } from './views/agenda.js';
import { renderTasks } from './views/tasks.js';
import { renderMini, renderCalendars } from './views/sidebar.js';
import { openPalette } from './palette.js';
import { openEditor, openNew } from './editor.js';
import { openSettings, openConflicts, renderOnboarding } from './settings.js';
import { scheduleReminders } from './notify.js';

const PREFS_KEY = 'agenda.prefs';
function loadPrefs() {
  try {
    return JSON.parse(localStorage.getItem(PREFS_KEY) || '{}');
  } catch (e) {
    return {};
  }
}

export const app = {
  prefs: loadPrefs(),
  state: {
    view: null,
    cursor: todayN(),
    rawEvents: [],
    events: [],
    tasks: [],
    calendars: [],
    version: 0,
    cachedMetaVersion: -1,
    cachedTasksIncludeDone: false,
    lastDayRendered: todayN(),
    info: null,
    hostInfo: {},
    agendaDays: 21,
    selDay: todayN(),
    ready: false,
  },
  call,
  host,
};
const S = app.state;
const VIEWS = ['agenda', 'days3', 'week', 'month', 'tasks'];
S.view = VIEWS.includes(app.prefs.view) ? app.prefs.view : isNarrow() ? 'days3' : 'week';

app.savePrefs = () => {
  try {
    localStorage.setItem(PREFS_KEY, JSON.stringify(app.prefs));
  } catch (e) {}
};

// ------------------------------------------------------------ thème
const media = matchMedia('(prefers-color-scheme: dark)');
app.applyTheme = () => {
  const t = app.prefs.theme === 'dark' || (app.prefs.theme !== 'light' && media.matches) ? 'dark' : 'light';
  document.documentElement.dataset.theme = t;
  document.documentElement.dataset.accent = app.prefs.accent || 'violet';
  const meta = document.querySelector('meta[name="theme-color"]');
  if (meta) meta.content = t === 'dark' ? '#0f0f13' : '#f7f6f2';
  try {
    window.AgendaAndroid?.setSystemBars?.(t === 'dark');
  } catch (e) {}
};
media.addEventListener('change', app.applyTheme);
app.toggleTheme = () => {
  const cur = document.documentElement.dataset.theme;
  app.prefs.theme = cur === 'dark' ? 'light' : 'dark';
  app.savePrefs();
  app.applyTheme();
};

// ------------------------------------------------------------ toasts
app.toast = (msg, opts = {}) => {
  const box = $('#toasts');
  const el = h(`<div class="toast ${opts.error ? 'error' : ''}"><span>${esc(msg)}</span></div>`);
  if (opts.undo) {
    const b = h('<button>Annuler</button>');
    b.onclick = () => {
      dismiss();
      app.undo();
    };
    el.append(b);
  }
  if (opts.action) {
    const b = h(`<button>${esc(opts.action.label)}</button>`);
    b.onclick = () => {
      dismiss();
      opts.action.run();
    };
    el.append(b);
  }
  box.append(el);
  const dismiss = () => {
    el.classList.add('leave');
    setTimeout(() => el.remove(), 220);
  };
  setTimeout(dismiss, opts.error ? 6000 : opts.undo ? 5500 : 3200);
  while (box.children.length > 3) box.firstChild.remove();
};
app.error = (e) => app.toast(e instanceof ApiError || e instanceof Error ? e.message : String(e), { error: true });

// ------------------------------------------------------------ actions
/** Marque une écriture locale : ses échos dans la boucle de surveillance ne sont pas « externes ». */
const local = { busy: 0, until: 0 };
const mark = (d) => {
  local.busy += d;
  local.until = Date.now() + 2500;
};
async function mutate(method, params) {
  mark(1);
  try {
    return await call(method, params);
  } finally {
    mark(-1);
  }
}
app.mutate = mutate;

app.act = async (method, params, label) => {
  try {
    const r = await mutate(method, params);
    if (r && r.version) S.version = r.version;
    S.cachedMetaVersion = -1;
    await app.refresh({ full: true });
    if (r && r.conflicts && r.conflicts.length) {
      app.toast(`Modifié ailleurs entre-temps : « ${r.conflicts.join(', ')} » conservé(s), votre version est dans les conflits`, { action: { label: 'Voir', run: () => openConflicts(app) } });
    } else if (label !== false) {
      app.toast(label || cap(r?.undo || 'Enregistré'), { undo: true });
    }
    scheduleReminders(app);
    return r;
  } catch (e) {
    app.error(e);
    S.cachedMetaVersion = -1;
    await app.refresh({ full: true });
    throw e;
  }
};
app.undo = async () => {
  try {
    const r = await mutate('undo');
    S.version = r.version;
    S.cachedMetaVersion = -1;
    await app.refresh({ full: true });
    app.toast(`Annulé : ${r.undone}`, { action: { label: 'Rétablir', run: app.redo } });
    scheduleReminders(app);
  } catch (e) {
    app.error(e);
  }
};
app.redo = async () => {
  try {
    const r = await mutate('redo');
    S.version = r.version;
    S.cachedMetaVersion = -1;
    await app.refresh({ full: true });
    app.toast(`Rétabli : ${r.redone}`);
  } catch (e) {
    app.error(e);
  }
};

/** Demande à l'utilisateur de choisir parmi des options (petite boîte de dialogue). */
app.choose = (title, text, options) =>
  new Promise((resolve) => {
    const layer = $('#layer');
    const el = h(`<div class="overlay" style="align-items:center"><div class="dialog" style="width:min(420px,100%)" role="dialog" aria-modal="true">
      <div class="dialog-head"><h2 style="font-size:24px">${esc(title)}</h2></div>
      <div class="dialog-body"><p style="margin:0;color:var(--text-2)">${esc(text)}</p></div>
      <div class="dialog-foot"></div></div></div>`);
    const foot = $('.dialog-foot', el);
    const done = (v) => {
      el.remove();
      document.removeEventListener('keydown', key, true);
      resolve(v);
    };
    const key = (e) => {
      if (e.key === 'Escape') {
        e.stopPropagation();
        done(null);
      }
    };
    document.addEventListener('keydown', key, true);
    for (const o of [{ label: 'Annuler', value: null }, ...options]) {
      const b = h(`<button class="btn ${o.primary ? 'primary' : ''}">${esc(o.label)}</button>`);
      b.onclick = () => done(o.value);
      foot.append(b);
    }
    el.addEventListener('pointerdown', (e) => {
      if (e.target === el) done(null);
    });
    layer.append(el);
    foot.lastChild.focus();
  });

/** Déplacement d'un événement (glisser-déposer), avec choix pour les séries. */
app.moveEvent = async (ev, start, end) => {
  if (ev.readonly) return app.toast('Abonnement en lecture seule', { error: true });
  let scope = 'one';
  if (ev.recurring) {
    scope = await app.choose('Événement répété', `Déplacer « ${ev.title} » :`, [
      { label: 'Toute la série', value: 'all' },
      { label: 'Cette occurrence', value: 'one', primary: true },
    ]);
    if (!scope) return app.render();
  }
  await app.act('move', { id: ev.id, start, end, occurrence: ev.occurrence, scope }, `« ${ev.title} » déplacé`).catch(() => {});
};

app.calendarColor = (name) => S.calendars.find((c) => c.name === name)?.color;
app.isHidden = (name) => (app.prefs.hiddenCals || []).includes(name || '') || S.calendars.find((c) => c.name === name)?.hidden;
app.applyCalendarFilter = () => {
  S.events = S.rawEvents.filter((e) => !app.isHidden(e.calendar));
  app.render();
};

// ------------------------------------------------------------ données
function range() {
  const c = S.cursor;
  switch (S.view) {
    case 'month': {
      const s = weekStart(monthStart(c));
      return [s, s + 42];
    }
    case 'week':
    case 'days3': {
      // deux pages de chaque côté : la grille en rend trois (balayage sans attente),
      // et deux balayages rapides de suite trouvent encore leurs données.
      const n = colsOf(S.view);
      const s = firstDay(S.view, c);
      return [s - 2 * n, s + 3 * n];
    }
    case 'agenda':
      return [todayN(), todayN() + S.agendaDays];
    default:
      return [todayN() - 7, todayN() + 35];
  }
}
app.range = range;

// Défilement en cours : un rendu reconstruit le DOM et couperait l'élan du doigt.
// Les mises à jour d'arrière-plan attendent donc la fin du défilement.
let lastScroll = 0;
document.addEventListener('scroll', () => (lastScroll = performance.now()), { capture: true, passive: true });
const scrollIdle = async () => {
  while (performance.now() - lastScroll < 350 || document.body.dataset.swiping || document.body.dataset.dragging) {
    await new Promise((r) => setTimeout(r, 120));
  }
};
// Doigt posé : reconstruire la grille maintenant casserait le geste qui commence.
let pointers = 0;
document.addEventListener('pointerdown', (e) => e.pointerType !== 'mouse' && pointers++, true);
for (const t of ['pointerup', 'pointercancel']) document.addEventListener(t, (e) => e.pointerType !== 'mouse' && (pointers = Math.max(0, pointers - 1)), true);
const gestureIdle = async () => {
  while (pointers || document.body.dataset.swiping || document.body.dataset.dragging) {
    await new Promise((r) => setTimeout(r, 60));
  }
};
const absOf = (t) => dayOf(t) * 1440 + mins(t);

let refreshing = null;
app.refresh = async (opts = {}) => {
  if (!S.info) return;
  if (opts.background) await scrollIdle();
  const run = async () => {
    const [a, b] = range();
    const needDone = S.view === 'tasks';
    const metaStale = opts.full || S.cachedMetaVersion !== S.version || (needDone && !S.cachedTasksIncludeDone);
    const reqs = [call('list', { from: ds(a), to: ds(b - 1), include_hidden: true, tasks: false })];
    if (metaStale) {
      reqs.push(call('tasks', { include_done: needDone }), call('calendars'));
    }
    const version = S.version;
    const res = await Promise.all(reqs);
    // Garde les événements déjà chargés hors de la plage demandée (pages visitées) tant
    // que rien n'a changé : revenir en arrière ne montre jamais une page vide.
    const lo = a * 1440;
    const hi = b * 1440;
    const near = (e) => absOf(e.end) > lo - 60 * 1440 && absOf(e.start) < hi + 60 * 1440;
    const outside = (e) => absOf(e.end) <= lo || absOf(e.start) >= hi;
    const kept = S.listVersion === version ? S.rawEvents.filter((e) => outside(e) && near(e)) : [];
    S.listVersion = version;
    S.rawEvents = kept.concat(res[0].events);
    if (metaStale) {
      S.tasks = res[1];
      S.calendars = res[2];
      S.cachedMetaVersion = S.version;
      S.cachedTasksIncludeDone = needDone;
    }
    S.events = S.rawEvents.filter((e) => !app.isHidden(e.calendar));
    await gestureIdle();
    app.render({ ifChanged: true });
  };
  // évite les rafraîchissements concurrents
  if (refreshing) {
    await refreshing;
  }
  refreshing = run().finally(() => (refreshing = null));
  return refreshing;
};

// ------------------------------------------------------------ rendu
/** Titre = le mois seulement (les dates sont déjà sur chaque colonne) ; l'année si ce n'est pas l'année en cours. */
export function monthTitle(a, b = a) {
  const A = ymd(a);
  const B = ymd(b);
  const yr = (y) => (y !== ymd(todayN()).y ? ` <em>${y}</em>` : '');
  if (A.m === B.m && A.y === B.y) return `${cap(MONTHS[A.m - 1])}${yr(A.y)}`;
  if (A.y === B.y) return `${cap(MONTHS_SHORT[A.m - 1])} – ${MONTHS_SHORT[B.m - 1]}${yr(B.y)}`;
  return `${cap(MONTHS_SHORT[A.m - 1])}${yr(A.y)} – ${MONTHS_SHORT[B.m - 1]}${yr(B.y)}`;
}
function title() {
  const c = S.cursor;
  switch (S.view) {
    case 'month':
      return monthTitle(c);
    case 'week':
    case 'days3': {
      const a = firstDay(S.view, c);
      return monthTitle(a, a + colsOf(S.view) - 1);
    }
    case 'agenda':
      return monthTitle(S.agendaTop ?? todayN());
    case 'tasks':
      return 'Tâches';
  }
  return 'Agenda';
}
app.monthTitle = monthTitle;
app.setTitle = (html) => {
  const t = $('#title .t');
  if (t && t.innerHTML !== html) t.innerHTML = html;
};

// Ce qui détermine l'écran : un rafraîchissement qui ne change rien ne reconstruit pas
// la vue (sinon chaque changement de page la reconstruisait deux fois).
let lastSig = '';
function signature() {
  const [a, b] = S.view === 'week' || S.view === 'days3' ? [firstDay(S.view, S.cursor) - colsOf(S.view), firstDay(S.view, S.cursor) + 2 * colsOf(S.view)] : range();
  const evs = S.events.filter((e) => absOf(e.end) >= a * 1440 && absOf(e.start) < b * 1440);
  return JSON.stringify([S.view, S.cursor, S.selDay, todayN(), S.agendaDays, evs, S.tasks, S.calendars]);
}

app.render = (opts = {}) => {
  if (!S.info) return;
  const sig = signature();
  if (opts.ifChanged && sig === lastSig && $('#view').dataset.view === S.view) return;
  lastSig = sig;
  const view = $('#view');
  S.lastDayRendered = todayN();
  app.setTitle(title());
  $('#title').disabled = S.view === 'tasks';
  for (const b of $$('[data-view]')) {
    const on = b.dataset.view === S.view;
    b.setAttribute(b.closest('.segmented') ? 'aria-pressed' : 'aria-current', on);
  }
  $('#arrows').style.visibility = S.view === 'agenda' || S.view === 'tasks' ? 'hidden' : '';
  $('#today-btn').hidden = S.view === 'tasks';
  $('#today-num').textContent = ymd(todayN()).d;
  const open = S.tasks.filter((t) => t.status !== 'done' && t.status !== 'cancelled').length;
  for (const c of $$('.task-count')) c.textContent = open || '';
  const sameView = view.dataset.view === S.view;
  const keepScroll = sameView ? view.firstElementChild?.querySelector?.('.week-body, .agenda, .cards') : null;
  view.dataset.view = S.view;
  view.slide = null;
  ({ month: renderMonth, week: renderWeek, days3: renderWeek, agenda: renderAgenda, tasks: renderTasks })[S.view](app, view, keepScroll);
  if (!isNarrow()) {
    renderMini(app, $('#mini'));
    renderCalendars(app, $('#cal-list'));
  }
};

/** Mise à jour légère chaque minute sans reconstruire le DOM de toute la vue. */
function tickNow() {
  if (document.visibilityState !== 'visible' || !S.info) return;
  const today = todayN();
  if (today !== S.lastDayRendered) {
    S.cachedMetaVersion = -1;
    app.refresh({ full: true, background: true });
    return;
  }
  if (S.view === 'week' || S.view === 'days3') {
    const line = $('.now-line');
    if (line) line.style.top = `calc(var(--hour) * ${nowMin() / 60})`;
  } else if (S.view === 'agenda') {
    scrollIdle().then(() => app.render());
  }
}

app.setView = (v) => {
  if (!v || v === S.view) return;
  S.view = v;
  app.prefs.view = v;
  app.savePrefs();
  $('#view').dataset.view = '';
  closeMini();
  return app.refresh();
};
/** Aller au jour n. `instant` : rendre tout de suite avec les données déjà chargées (pages voisines), puis actualiser. */
app.go = (n, opts = {}) => {
  S.cursor = n;
  S.selDay = n;
  if (opts.instant) app.render();
  return app.refresh();
};
app.step = (k) => {
  const v = $('#view');
  const go = () => {
    if (S.view === 'month') app.go(addMonths(S.cursor, k));
    else if (S.view === 'week' || S.view === 'days3') app.go(S.cursor + k * colsOf(S.view), { instant: true });
  };
  if (v.slide) v.slide(k);
  else go();
};
/** Animation des pistes de la grille horaire vers la page voisine (flèches, clavier, molette). */
app.slideTracks = (box, vp, dir, then) => {
  const tracks = [...box.querySelectorAll('.track')];
  if (matchMedia('(prefers-reduced-motion: reduce)').matches || !vp.clientWidth) return then();
  for (const t of tracks) {
    t.style.transition = 'transform 200ms cubic-bezier(.2,.8,.2,1)';
    t.style.transform = `translate3d(${((-1 - dir) * 100) / 3}%,0,0)`;
  }
  setTimeout(then, 200);
};
app.today = () => {
  if (S.view === 'agenda') {
    const a = $('#view .agenda');
    if (a) a.scrollTo({ top: 0, behavior: 'smooth' });
    return;
  }
  app.go(todayN());
};
app.openEditor = (item) => openEditor(app, item);
app.openNew = (defaults) => openNew(app, defaults);
app.openPalette = (mode, text) => openPalette(app, mode, text);

// ------------------------------------------------------------ changements externes
async function watchLoop() {
  for (;;) {
    try {
      const r = await call('changes', { since: S.version, wait: 25000 });
      showConflicts(r.conflicts);
      if (r.version !== S.version) {
        const external = S.version !== 0 && local.busy === 0 && Date.now() > local.until;
        S.version = r.version;
        S.cachedMetaVersion = -1;
        await app.refresh({ full: true, background: true });
        scheduleReminders(app);
        if (external && document.visibilityState === 'visible') app.toast('Agenda mis à jour (modification externe)');
      }
    } catch (e) {
      await new Promise((res) => setTimeout(res, 4000));
    }
  }
}

function showConflicts(n) {
  const b = $('#banner');
  if (!n) {
    b.hidden = true;
    return;
  }
  b.hidden = false;
  b.innerHTML = `${icon('alert')}<span style="flex:1"><b>${n} conflit${n > 1 ? 's' : ''} de synchronisation</b> — deux versions d'un même élément existent. Rien n'a été perdu.</span><button class="btn">Résoudre</button>`;
  $('button', b).onclick = () => openConflicts(app);
}
app.showConflicts = showConflicts;

// ------------------------------------------------------------ mini-calendrier sous le titre
function closeMini() {
  const p = $('#mini-pop');
  if (!p || p.hidden) return false;
  p.hidden = true;
  delete p.dataset.open;
  $('#title').setAttribute('aria-expanded', 'false');
  return true;
}
function toggleMini() {
  const p = $('#mini-pop');
  if (!p.hidden) return closeMini();
  renderMini(app, p, () => closeMini());
  p.hidden = false;
  $('#title').setAttribute('aria-expanded', 'true');
}
app.closeMini = closeMini;
document.addEventListener('pointerdown', (e) => {
  if (!e.target.closest('#mini-pop, #title')) closeMini();
});

// Bouton Retour Android : ferme modale / fiche / menu latéral avant de quitter.
window.__agendaHandleBack = () => {
  const layer = $('#layer');
  if (layer && layer.children.length) {
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    return true;
  }
  if (closeMini()) return true;
  return false;
};

// ------------------------------------------------------------ événements globaux
document.addEventListener('click', (e) => {
  const v = e.target.closest('[data-view]');
  if (v && !v.closest('#view')) return app.setView(v.dataset.view);
  const a = e.target.closest('[data-act]');
  if (!a) return;
  switch (a.dataset.act) {
    case 'prev':
      return app.step(-1);
    case 'next':
      return app.step(1);
    case 'today':
      return app.today();
    case 'palette':
      return app.openPalette('search');
    case 'new':
      return app.openPalette('create');
    case 'settings':
      closeMini();
      return openSettings(app);
    case 'theme':
      return app.toggleTheme();
    case 'mini':
      return toggleMini();
  }
});

document.addEventListener('keydown', (e) => {
  if (!S.info) return;
  const inField = e.target.closest('input, textarea, select, [contenteditable]');
  const mod = e.ctrlKey || e.metaKey;
  if (mod && e.key.toLowerCase() === 'k') {
    e.preventDefault();
    return app.openPalette('search');
  }
  if ($('#layer').children.length) return;
  if (inField) return;
  if (mod && e.key.toLowerCase() === 'z') {
    e.preventDefault();
    return e.shiftKey ? app.redo() : app.undo();
  }
  if (mod && e.key.toLowerCase() === 'y') {
    e.preventDefault();
    return app.redo();
  }
  if (mod || e.altKey) return;
  const k = e.key;
  if (k === 'Escape' && closeMini()) return;
  if (k === 'n' || k === 'N') {
    e.preventDefault();
    app.openPalette('create');
  } else if (k === '/') {
    e.preventDefault();
    app.openPalette('search');
  } else if (k === 't') app.today();
  else if (k === 'j' || k === 'ArrowRight') app.step(1);
  else if (k === 'k' || k === 'ArrowLeft') app.step(-1);
  else if (k === 'm') app.setView('month');
  else if (k === 's' || k === 'w') app.setView('week');
  else if (k === '3') app.setView('days3');
  else if (k === 'a' || k === 'p') app.setView('agenda');
  else if (k === 'x') app.setView('tasks');
  else if (k === '?') app.openPalette('search', '>');
});

// Rotation ou redimensionnement : re-rendre seulement si la disposition change
// (téléphone ↔ grand écran) ou si la largeur change (colonnes, onglets).
let lastLayout = `${isNarrow()}|${innerWidth}`;
window.addEventListener('resize', () => {
  clearTimeout(window.__rz);
  window.__rz = setTimeout(() => {
    const now = `${isNarrow()}|${innerWidth}`;
    if (now === lastLayout) return;
    lastLayout = now;
    app.refresh();
  }, 150);
});
setInterval(tickNow, 60000);
document.addEventListener('visibilitychange', () => {
  if (document.visibilityState === 'visible' && S.info) {
    S.cachedMetaVersion = -1;
    app.refresh({ full: true, background: true });
    scheduleReminders(app);
  }
});

// ------------------------------------------------------------ démarrage
app.start = async () => {
  app.applyTheme();
  try {
    await call('set_timezone', { tz: Intl.DateTimeFormat().resolvedOptions().timeZone });
  } catch (e) {}
  try {
    S.hostInfo = await call('host_info');
  } catch (e) {
    S.hostInfo = {};
  }
  try {
    S.info = await call('info');
  } catch (e) {
    S.info = null;
  }
  if (!S.info) {
    renderOnboarding(app, $('#view'));
    return;
  }
  S.version = S.info.version;
  $('#view').dataset.view = '';
  await app.refresh({ full: true }).catch(app.error);
  showConflicts(S.info.conflicts);
  if (S.info.invalid && S.info.invalid.length) {
    app.toast(`${S.info.invalid.length} fichier(s) illisible(s) ignoré(s) : ${S.info.invalid[0].id}`, { error: true });
  }
  S.ready = true;
  document.body.dataset.ready = '1';
  scheduleReminders(app);
  watchLoop();
};

app.opened = async () => {
  S.info = await call('info');
  S.version = S.info.version;
  S.cachedMetaVersion = -1;
  S.cursor = todayN();
  $('#view').dataset.view = '';
  await app.refresh({ full: true });
  if (!S.ready) {
    S.ready = true;
    document.body.dataset.ready = '1';
    watchLoop();
  }
  scheduleReminders(app);
};

window.agendaApp = app;
app.start();
