// Vue Tâches : colonnes par statut, ajout rapide, glisser-déposer entre colonnes.
//
// Grand écran : les quatre colonnes côte à côte.
// Téléphone : une colonne à la fois, plein écran ; les onglets de statut restent
// visibles en haut avec leurs compteurs (rien ne se perd hors de l'écran). On passe
// d'une colonne à l'autre par un balayage horizontal ou un appui sur l'onglet. Pour
// changer le statut d'une tâche : appui long, puis la déposer sur un onglet.
import { esc, todayN, dayOf, h, isNarrow } from '../util.js';
import { draggable } from '../dnd.js';
import { swipe } from '../swipe.js';
import { taskPills } from './agenda.js';

const LANES = [
  { k: 'todo', t: 'À faire', c: 'var(--text-3)' },
  { k: 'doing', t: 'En cours', c: 'var(--accent)' },
  { k: 'waiting', t: 'En attente', c: 'var(--warn)' },
  { k: 'done', t: 'Terminé', c: 'var(--ok)' },
];
const PRIO = { high: 0, normal: 1, low: 2 };

/** Groupes par échéance, pour lire une longue liste sans tout faire défiler. */
function groups(list, today) {
  const g = [
    ['En retard', (d) => d !== null && d < today],
    ["Aujourd'hui", (d) => d === today],
    ['Cette semaine', (d) => d !== null && d > today && d <= today + 7],
    ['Plus tard', (d) => d !== null && d > today + 7],
    ['Sans échéance', (d) => d === null],
  ];
  const due = (t) => (t.due ? dayOf(t.due) : null);
  return g.map(([name, test]) => [name, list.filter((t) => test(due(t)))]).filter(([, l]) => l.length);
}

export function renderTasks(app, el, keep) {
  const S = app.state;
  const today = todayN();
  const narrow = isNarrow();
  const scrolls = keep ? [...el.querySelectorAll('.cards')].map((c) => c.scrollTop) : [];
  const draft = el.querySelector('.task-add input')?.value || '';
  const hadFocus = document.activeElement?.matches?.('.task-add input');
  const byLane = Object.fromEntries(LANES.map((l) => [l.k, []]));
  for (const t of S.tasks) {
    if (t.status === 'cancelled') continue;
    (byLane[t.status] || byLane.todo).push(t);
  }
  const key = (t) => [t.due ? dayOf(t.due) : 1e9, PRIO[t.priority] ?? 1, t.due || ''];
  for (const k of ['todo', 'doing', 'waiting']) {
    byLane[k].sort((a, b) => {
      const p = key(a);
      const q = key(b);
      return p[0] - q[0] || p[1] - q[1] || p[2].localeCompare(q[2]) || a.title.localeCompare(b.title);
    });
  }
  byLane.done.sort((a, b) => (b.done_at || '').localeCompare(a.done_at || ''));
  byLane.done = byLane.done.slice(0, 40);
  if (S.taskLane === undefined) S.taskLane = 0;
  const idx = S.taskLane;

  const card = (t) => {
    const done = t.status === 'done';
    const late = t.due && dayOf(t.due) < today && !done;
    return `<div class="tcard ${late ? 'late' : ''}" data-id="${esc(t.id)}">
      <button class="check ${done ? 'on' : ''} ${t.priority === 'high' ? 'prio-high' : ''}" data-check aria-label="${done ? 'Rouvrir' : 'Terminer'}"></button>
      <div class="body ${done ? 'done-txt' : ''}"><b>${esc(t.title)}</b><div class="meta">${taskPills(t)}</div></div></div>`;
  };
  const laneBody = (l) => {
    const list = byLane[l.k];
    if (!list.length) return `<div class="empty-lane">Aucune tâche</div>`;
    if (l.k === 'done' || list.length < 6) return list.map(card).join('');
    return groups(list, today).map(([name, items]) => `<div class="tgroup"><span>${name}</span><small>${items.length}</small></div>${items.map(card).join('')}`).join('');
  };

  el.innerHTML = `<div class="tasks ${keep ? '' : 'swap'}">
    <form class="task-add"><input placeholder="${narrow ? 'Nouvelle tâche… « vendredi !haute #cours »' : 'Nouvelle tâche… ex. « Rendre le rapport vendredi !haute #cours »'}" aria-label="Nouvelle tâche" autocomplete="off" enterkeyhint="done"><button class="btn primary">Ajouter</button></form>
    <div class="lane-tabs" role="tablist">${LANES.map((l, i) => `<button role="tab" data-status="${l.k}" data-tab="${i}" aria-selected="${i === idx}" style="--c:${l.c}"><i></i>${l.t}<span class="count">${byLane[l.k].length}</span></button>`).join('')}<span class="lane-ink" aria-hidden="true"></span></div>
    <div class="board"><div class="board-track" style="--lane:${idx}">${LANES.map((l) => `<section class="lane" data-status="${l.k}" style="--c:${l.c}"><h4><i></i>${l.t}<span class="count">${byLane[l.k].length}</span></h4><div class="cards">${laneBody(l)}</div></section>`).join('')}</div></div></div>`;
  el.querySelectorAll('.cards').forEach((c, i) => (c.scrollTop = scrolls[i] || 0));

  const board = el.querySelector('.board');
  const track = el.querySelector('.board-track');
  const tabs = el.querySelector('.lane-tabs');
  const ink = tabs.querySelector('.lane-ink');
  const placeInk = () => {
    const b = tabs.querySelector(`[data-tab="${S.taskLane}"]`);
    if (!b || !b.offsetWidth) return;
    ink.style.width = b.offsetWidth + 'px';
    ink.style.transform = `translateX(${b.offsetLeft}px)`;
  };
  const selectLane = (i, anim = true) => {
    S.taskLane = Math.max(0, Math.min(LANES.length - 1, i));
    track.style.transition = anim ? '' : 'none';
    track.style.setProperty('--lane', S.taskLane);
    tabs.querySelectorAll('[data-tab]').forEach((b) => b.setAttribute('aria-selected', +b.dataset.tab === S.taskLane));
    placeInk();
    tabs.querySelector(`[data-tab="${S.taskLane}"]`)?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  };
  requestAnimationFrame(placeInk);
  tabs.onclick = (e) => {
    const b = e.target.closest('[data-tab]');
    if (b) selectLane(+b.dataset.tab);
  };
  swipe(board, {
    enabled: isNarrow,
    tracks: () => [track],
    width: () => board.clientWidth,
    base: () => -S.taskLane,
    can: (dir) => S.taskLane + dir >= 0 && S.taskLane + dir < LANES.length,
    commit: (dir) => selectLane(S.taskLane + dir, false),
  });

  const input = el.querySelector('.task-add input');
  input.value = draft;
  if (hadFocus) input.focus();
  el.querySelector('.task-add').onsubmit = async (e) => {
    e.preventDefault();
    const text = input.value.trim();
    if (!text) return;
    input.value = '';
    try {
      const r = await app.act('add', { text, kind: 'task' }, false);
      app.toast(`Ajoutée : ${r.summary}`, { undo: true });
    } catch (err) {
      input.value = text;
    }
  };
  const byId = new Map(S.tasks.map((t) => [t.id, t]));
  // cible : une colonne (grand écran) ou un onglet de statut (téléphone)
  const laneAt = (x, y) => document.elementFromPoint(x, y)?.closest?.('.lane, .lane-tabs [data-status]');
  for (const c of el.querySelectorAll('.tcard')) {
    const t = byId.get(c.dataset.id);
    let ghost = null;
    let lane = null;
    draggable(c, {
      filter: (e) => !e.target.closest('[data-check]'),
      click: () => app.openEditor(t),
      start: () => {
        c.classList.add('dragging');
        c.style.pointerEvents = 'none';
        el.querySelector('.tasks').classList.add('dragging-task');
        ghost = h(`<div class="tcard lifted" style="position:fixed;z-index:70;pointer-events:none;width:${c.offsetWidth}px">${c.innerHTML}</div>`);
        document.body.append(ghost);
      },
      move: (e) => {
        ghost.style.left = e.clientX - 20 + 'px';
        ghost.style.top = e.clientY - 20 + 'px';
        const l = laneAt(e.clientX, e.clientY);
        if (l !== lane) {
          lane?.classList.remove('drop');
          lane = l;
          lane?.classList.add('drop');
        }
      },
      end: () => {
        ghost?.remove();
        lane?.classList.remove('drop');
        c.style.pointerEvents = '';
        el.querySelector('.tasks')?.classList.remove('dragging-task');
        const st = lane?.dataset.status;
        if (!st || st === t.status) return app.render();
        if (st === 'done') app.act('task_done', { id: t.id, done: true }, `✓ ${t.title}`).catch(() => {});
        else app.act('update', { id: t.id, fields: { status: st, done_at: null } }, `« ${t.title} » → ${LANES.find((l) => l.k === st).t}`).catch(() => {});
      },
      cancel: () => {
        ghost?.remove();
        lane?.classList.remove('drop');
        el.querySelector('.tasks')?.classList.remove('dragging-task');
        app.render();
      },
    });
    c.querySelector('[data-check]').addEventListener('click', (e) => {
      e.stopPropagation();
      const done = t.status !== 'done';
      e.currentTarget.classList.toggle('on', done);
      setTimeout(() => app.act('task_done', { id: t.id, done }, done ? `✓ ${t.title}` : `Rouverte : ${t.title}`).catch(() => {}), 180);
    });
  }
}
