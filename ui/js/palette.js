// Palette : créer en langage naturel (avec aperçu), rechercher, lancer une commande.
import { $, esc, icon, h, debounce, todayN, dayOf, fmtDay, timeOf, cap } from './util.js';
import { openSettings, openConflicts, importIcs, exportIcs, updateSubscriptions, showShortcuts } from './settings.js';

const fold = (s) => s.normalize('NFD').replace(/[̀-ͯ]/g, '').toLowerCase();

function commands(app) {
  const c = [
    ['today', 'Go to today', 'T', () => app.today()],
    ['list', 'Schedule view', 'P', () => app.setView('agenda')],
    ['days3', '3-day view', '3', () => app.setView('days3')],
    ['week7', 'Week view', 'W', () => app.setView('week')],
    ['month', 'Month view', 'M', () => app.setView('month')],
    ['tasks', 'Tasks view', 'X', () => app.setView('tasks')],
    ['moon', 'Toggle light / dark theme', '', () => app.toggleTheme()],
    ['undo', 'Undo last action', 'Ctrl Z', () => app.undo()],
    ['undo', 'Redo', 'Ctrl ⇧ Z', () => app.redo()],
    ['alert', 'Resolve conflicts', '', () => openConflicts(app)],
    ['refresh', 'Refresh subscriptions', '', () => updateSubscriptions(app)],
    ['upload', 'Import .ics file', '', () => importIcs(app)],
    ['download', 'Export .ics', '', () => exportIcs(app)],
    ['gear', 'Settings', '', () => openSettings(app)],
    ['sparkle', 'Keyboard shortcuts & syntax', '?', () => showShortcuts(app)],
  ];
  return c.map(([ic, label, key, run]) => ({ type: 'cmd', ic, label, key, run }));
}

export function openPalette(app, mode = 'search', initial = '') {
  const layer = $('#layer');
  if (layer.querySelector('.palette')) return;
  const placeholder = mode === 'create' ? 'New… "Dentist Friday 2pm-3pm @Clinic #health"' : 'Search, create ("Report tomorrow !high") or > command';
  const el = h(`<div class="overlay" role="dialog" aria-modal="true" aria-label="Command palette">
    <div class="palette"><div class="palette-input">${icon(mode === 'create' ? 'plus' : 'search')}<input placeholder="${esc(placeholder)}" autocomplete="off" spellcheck="false" aria-label="Text"><span class="kbd">Esc</span></div>
    <div class="palette-list" role="listbox"></div>
    <div class="palette-foot"><span><b>Enter</b> confirm</span><span><b>Tab</b> event ⇄ task</span><span><b>⇧ Enter</b> create &amp; edit</span><span><b>&gt;</b> commands</span></div></div></div>`);
  const input = $('input', el);
  const list = $('.palette-list', el);
  let items = [];
  let sel = 0;
  let kindOverride = null;
  let seq = 0;
  let preview = null;

  const close = () => {
    el.remove();
    document.removeEventListener('keydown', onKey, true);
  };

  const draw = () => {
    let html = '';
    let lastType = '';
    items.forEach((it, i) => {
      const sect = { create: 'Create', item: 'Results', cmd: 'Commands' }[it.type];
      if (sect !== lastType) {
        html += `<div class="sect">${sect}</div>`;
        lastType = sect;
      }
      const selAttr = `aria-selected="${i === sel}" data-i="${i}" role="option"`;
      if (it.type === 'create') {
        const f = it.p.fields;
        const chips = [f.location && `@${esc(f.location)}`, ...(f.tags || []).map((t) => `#${esc(t)}`), f.calendar && `+${esc(f.calendar)}`].filter(Boolean).map((c) => `<span class="pill">${c}</span>`).join('');
        html += `<div class="opt create" ${selAttr}><span class="ico">${icon(it.kind === 'task' ? 'tasks' : 'month')}</span>
          <span class="txt"><b>${esc(f.title || '(untitled)')}</b><small>${esc(it.summary)}</small>${chips ? `<span class="preview-fields">${chips}</span>` : ''}</span>
          <span class="kind">${it.kind === 'task' ? 'Task' : 'Event'} ⇥</span></div>`;
      } else if (it.type === 'item') {
        const r = it.r;
        const when = r.when ? (r.when.length > 10 ? `${cap(fmtDay(dayOf(r.when)))} · ${timeOf(r.when)}` : cap(fmtDay(dayOf(r.when)))) : 'no date';
        html += `<div class="opt" ${selAttr}><span class="ico">${icon(r.kind === 'task' ? 'tasks' : r.recurring ? 'repeat' : 'month')}</span>
          <span class="txt"><b>${esc(r.title)}</b><small>${esc(when)}${r.status ? ' · ' + esc({ todo: 'to do', doing: 'in progress', waiting: 'waiting', done: 'done', cancelled: 'cancelled' }[r.status] || r.status) : ''}</small></span></div>`;
      } else {
        html += `<div class="opt" ${selAttr}><span class="ico">${icon(it.ic)}</span><span class="txt"><b>${esc(it.label)}</b></span>${it.key ? `<span class="kbd">${esc(it.key)}</span>` : ''}</div>`;
      }
    });
    if (!items.length) html = `<div class="empty">Type a sentence to create, or a word to search.</div>`;
    list.innerHTML = html;
    list.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' });
  };

  const update = debounce(async () => {
    const q = input.value.trim();
    const my = ++seq;
    const cmds = commands(app);
    if (q.startsWith('>')) {
      const f = fold(q.slice(1).trim());
      items = cmds.filter((c) => fold(c.label).includes(f));
      sel = 0;
      return draw();
    }
    const out = [];
    const tasks = [];
    if (q) {
      try {
        const [p, found] = await Promise.all([app.call('parse', { text: q }), mode === 'create' || q.length < 2 ? Promise.resolve([]) : app.call('search', { q, limit: 8 })]);
        if (my !== seq) return;
        preview = p;
        const kind = kindOverride || p.kind;
        out.push({ type: 'create', p, kind, summary: kindSummary(p, kind) });
        for (const r of found) tasks.push({ type: 'item', r });
      } catch (e) {
        return;
      }
    }
    const f = fold(q);
    const cm = q ? cmds.filter((c) => f.length >= 2 && fold(c.label).includes(f)).slice(0, 4) : mode === 'create' ? [] : cmds.slice(0, 6);
    items = mode === 'search' && tasks.length ? [...tasks, ...out, ...cm] : [...out, ...tasks, ...cm];
    sel = 0;
    draw();
  }, 70);

  const kindSummary = (p, kind) => {
    if (kind === p.kind) return p.summary;
    const f = p.fields;
    return kind === 'task'
      ? `Task${f.start || f.due ? ' · due ' + fmtDay(dayOf(f.start || f.due)) : ''}`
      : `Event · ${fmtDay(dayOf(f.due || new Date().toISOString().slice(0, 10)))} · all day`;
  };

  const run = async (i, detail = false) => {
    const it = items[i];
    if (!it) return;
    if (it.type === 'create') {
      close();
      try {
        const r = await app.act('add', { text: input.value.trim(), kind: it.kind }, false);
        app.toast(`Created: ${r.summary}`, { undo: true });
        const d = it.p.fields.start || it.p.fields.due;
        if (d && app.state.view !== 'tasks' && it.kind === 'event') app.go(dayOf(d));
        if (detail) {
          const full = await app.call('get', { id: r.id });
          app.openEditor(full);
        }
      } catch (e) {}
    } else if (it.type === 'item') {
      close();
      const full = await app.call('get', { id: it.r.id }).catch(app.error);
      if (full) app.openEditor(full);
    } else {
      close();
      it.run();
    }
  };

  const onKey = (e) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      close();
    } else if (e.key === 'ArrowDown') {
      e.preventDefault();
      sel = Math.min(items.length - 1, sel + 1);
      draw();
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      sel = Math.max(0, sel - 1);
      draw();
    } else if (e.key === 'Enter') {
      e.preventDefault();
      run(sel, e.shiftKey);
    } else if (e.key === 'Tab') {
      const c = items.find((x) => x.type === 'create');
      if (c) {
        e.preventDefault();
        kindOverride = c.kind === 'task' ? 'event' : 'task';
        c.kind = kindOverride;
        c.summary = kindSummary(c.p, c.kind);
        draw();
      }
    }
  };
  document.addEventListener('keydown', onKey, true);
  list.addEventListener('click', (e) => {
    const o = e.target.closest('[data-i]');
    if (!o) return;
    const i = +o.dataset.i;
    if (e.target.closest('.kind') && items[i].type === 'create') {
      kindOverride = items[i].kind === 'task' ? 'event' : 'task';
      items[i].kind = kindOverride;
      items[i].summary = kindSummary(items[i].p, kindOverride);
      return draw();
    }
    run(i);
  });
  el.addEventListener('pointerdown', (e) => {
    if (e.target === el) close();
  });
  input.addEventListener('input', () => {
    kindOverride = null;
    update();
  });
  layer.append(el);
  input.value = initial;
  input.focus();
  update();
  void preview;
}
