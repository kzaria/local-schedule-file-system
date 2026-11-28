// Vues « 3 jours » et « Semaine » : grille horaire en cases, placement optimisé,
// glisser-déposer et balayage horizontal.
//
// La grille rend trois pages côte à côte (précédente, actuelle, suivante) dans des
// « pistes » décalées d'une page : au doigt, le balayage fait glisser les pistes et
// montre la vraie page voisine ; à la fin, on rend la nouvelle page centrée, identique
// à ce qui est déjà à l'écran (aucun saut visuel).
import { esc, todayN, weekStart, dayOf, mins, hm, fromAbs, ds, ymd, DAYS_SHORT, nowMin, fmtDur, h, wd } from '../util.js';
import { draggable, autoScroll } from '../dnd.js';
import { swipe } from '../swipe.js';
import { span } from './month.js';

const SNAP = 15;

// Pavé tactile : un geste horizontal = une page, même avec l'inertie (on attend un
// temps calme). L'état vit hors du rendu : la grille est reconstruite après chaque page.
const wheel = { x: 0, last: 0, armed: true };
function onWheel(app, e) {
  const now = performance.now();
  if (now - wheel.last > 250) {
    wheel.armed = true;
    wheel.x = 0;
  }
  wheel.last = now;
  if (!wheel.armed || Math.abs(e.deltaX) <= Math.abs(e.deltaY)) return;
  wheel.x += e.deltaX;
  if (Math.abs(wheel.x) > 50) {
    wheel.armed = false;
    app.step(Math.sign(wheel.x));
  }
}
const SLOTS = '<div class="slots" aria-hidden="true">' + '<i></i>'.repeat(24) + '</div>';

/** Numéro de semaine ISO-8601 pour un numéro de jour. */
export function isoWeek(dayNum) {
  const d = new Date(dayNum * 864e5);
  const thu = new Date(Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate() + 3 - ((d.getUTCDay() + 6) % 7)));
  const jan4 = new Date(Date.UTC(thu.getUTCFullYear(), 0, 4));
  return 1 + Math.round(((thu - jan4) / 864e5 - 3 + ((jan4.getUTCDay() + 6) % 7)) / 7);
}

/** Premier jour affiché par la vue. */
export const firstDay = (view, cursor) => (view === 'week' ? weekStart(cursor) : cursor);
export const colsOf = (view) => (view === 'week' ? 7 : 3);

/**
 * Répartit les segments d'un jour en colonnes quand ils se chevauchent,
 * puis étend chaque segment sur les colonnes libres à sa droite (`span`).
 */
function layout(segs) {
  segs.sort((a, b) => a.s - b.s || b.e - a.e);
  let cluster = [];
  let clusterEnd = -1;
  const endOf = (g) => Math.max(g.e, g.s + 22);
  const flush = () => {
    const colEnds = [];
    for (const g of cluster) {
      let c = colEnds.findIndex((end) => end <= g.s);
      if (c < 0) {
        c = colEnds.length;
        colEnds.push(0);
      }
      colEnds[c] = endOf(g);
      g.col = c;
    }
    const total = colEnds.length;
    for (const g of cluster) {
      g.cols = total;
      let sp = 1;
      while (g.col + sp < total) {
        const nextCol = g.col + sp;
        const collides = cluster.some((o) => o.col === nextCol && o.s < endOf(g) && endOf(o) > g.s);
        if (collides) break;
        sp++;
      }
      g.span = sp;
    }
    cluster = [];
  };
  for (const g of segs) {
    if (g.s >= clusterEnd && cluster.length) flush();
    cluster.push(g);
    clusterEnd = Math.max(clusterEnd, endOf(g));
  }
  if (cluster.length) flush();
  return segs;
}

export function renderWeek(app, el, keep) {
  const S = app.state;
  const ncol = colsOf(S.view);
  const first = firstDay(S.view, S.cursor);
  const N = ncol * 3;
  const d0 = first - ncol;
  const days = Array.from({ length: N }, (_, i) => d0 + i);
  const today = todayN();
  const nowM = nowMin();
  const nowAbs = today * 1440 + nowM;
  const scrollTop = keep ? keep.scrollTop : null;

  // bandeau « journée entière » : événements sur la journée ou de 24 h et plus
  const evs = S.events.map((e, i) => {
    const a = dayOf(e.start) * 1440 + mins(e.start);
    const b = dayOf(e.end) * 1440 + mins(e.end);
    return { e, i, a, b, top: e.all_day || b - a >= 1440, sp: span(e) };
  });
  // Rangées calculées page par page : une page s'affiche toujours pareil, qu'elle soit
  // voisine ou centrée. La hauteur du bandeau est celle de la page visible ; pendant
  // un balayage elle passe en douceur à celle de la page qui arrive (pas de saut).
  const tops = evs.filter((x) => x.top).sort((p, q) => p.sp[0] - q.sp[0] || q.sp[1] - p.sp[1]);
  const need = [0, 0, 0];
  let allday = '';
  for (let p = 0; p < 3; p++) {
    const p0 = d0 + p * ncol;
    const p1 = p0 + ncol - 1;
    const lanes = [];
    for (const x of tops) {
      if (x.sp[0] > p1 || x.sp[1] < p0) continue;
      const a = Math.max(x.sp[0], p0) - d0;
      const b = Math.min(x.sp[1], p1) - d0;
      let l = lanes.findIndex((row) => row.every((v, k) => !v || k < a || k > b));
      if (l < 0) {
        l = lanes.length;
        lanes.push(new Array(N).fill(false));
      }
      for (let k = a; k <= b; k++) lanes[l][k] = true;
      const cls = ['chip', 'bar', x.sp[0] < p0 ? 'cont-l' : '', x.sp[1] > p1 ? 'cont-r' : '', x.e.status === 'cancelled' ? 'cancelled' : ''].join(' ');
      allday += `<div class="${cls}" data-i="${x.i}" style="grid-column:${a + 1} / span ${b - a + 1};grid-row:${l + 1};--c:${esc(x.e.color)}" title="${esc(x.e.title)}"><span class="n">${esc(x.e.title)}</span></div>`;
    }
    need[p] = lanes.length;
  }
  const nl = Math.max(...need);
  // hauteur du bandeau pour n rangées : 24 px par rangée, 2 px entre, 4 px en haut et en bas
  const rowH = (n) => (n ? n * 24 + (n - 1) * 2 + 8 : 0);

  let head = '';
  let cols = '';
  for (const n of days) {
    const { d } = ymd(n);
    const isToday = n === today;
    const isWknd = wd(n) >= 5;
    head += `<div class="h ${isToday ? 'today' : ''} ${isWknd ? 'weekend' : ''}" data-day="${n}"><small>${DAYS_SHORT[wd(n)].replace('.', '')}</small><b>${d}</b></div>`;
    const segs = [];
    const lo = n * 1440;
    const hi = lo + 1440;
    for (const x of evs) {
      if (x.top) continue;
      if (x.b <= lo || x.a >= hi) {
        if (!(x.a === x.b && x.a >= lo && x.a < hi)) continue;
      }
      segs.push({ x, s: Math.max(x.a, lo) - lo, e: Math.min(Math.max(x.b, x.a + SNAP), hi) - lo, cut: x.a < lo || x.b > hi });
    }
    let inner = SLOTS;
    for (const g of layout(segs)) {
      const e = g.x.e;
      const dur = g.e - g.s;
      const tiny = dur < 30;
      const short = dur < 55;
      const compact = dur < 75;
      const w = (100 * g.span) / g.cols;
      const leftPct = (100 * g.col) / g.cols;
      const cls = ['ev', tiny ? 'tiny' : short ? 'short' : compact ? 'compact' : '', g.cols > 1 && g.span === 1 ? 'narrow' : '', g.x.b <= nowAbs ? 'past' : '', e.readonly ? 'readonly' : '', e.status === 'cancelled' ? 'cancelled' : ''].filter(Boolean).join(' ');
      const timeStr = `${hm(mins(e.start))} – ${hm(mins(e.end))}`;
      const locStr = e.location && !short ? ` · ${esc(e.location)}` : '';
      const rec = e.recurring ? ' ↻' : '';
      const meta = tiny ? '' : short ? `${hm(mins(e.start))}${rec}` : `${timeStr}${locStr}${rec}`;
      const tip = `${e.title}\n${timeStr}${e.location ? ' · ' + e.location : ''}`;
      inner += `<div class="${cls}" data-i="${g.x.i}" data-day="${n}" title="${esc(tip)}" style="top:calc(var(--hour) * ${g.s / 60});height:max(20px, calc(var(--hour) * ${dur / 60} - 2px));left:calc(${leftPct}% + 1px);width:calc(${w}% - 2px);--c:${esc(e.color)}">
        <b>${esc(e.title)}</b>${meta ? `<div class="meta">${meta}</div>` : ''}${!e.readonly && !g.cut ? '<div class="resize"></div>' : ''}</div>`;
    }
    if (isToday) inner += `<div class="now-line" style="top:calc(var(--hour) * ${nowM / 60})"></div>`;
    cols += `<div class="day-col ${isToday ? 'today' : ''} ${isWknd ? 'weekend' : ''}" data-day="${n}">${inner}</div>`;
  }
  const hasToday = days.slice(ncol, 2 * ncol).includes(today);
  let hours = '<div class="hours">';
  for (let i = 1; i < 24; i++) hours += `<span style="top:calc(var(--hour) * ${i})">${String(i).padStart(2, '0')}:00</span>`;
  hours += '</div>';

  const wkNum = isoWeek(first);
  const allDayHtml = nl
    ? `<div class="week-allday" style="height:${rowH(need[1])}px${need[1] ? '' : ';border-bottom-width:0'}"><div class="lbl">jour</div><div class="vp"><div class="track" style="grid-template-rows:repeat(${nl}, 24px)">${days.map((_, k) => `<div class="col" style="grid-column:${k + 1}"></div>`).join('')}${allday}</div></div></div>`
    : '';

  el.innerHTML = `<div class="week ${keep ? '' : 'swap'}"><div class="week-box c${ncol}" style="--cols:${ncol};--n:${N}">
    <div class="week-head"><div class="wk-num" title="Semaine ${wkNum}">${wkNum}</div><div class="vp"><div class="track">${head}</div></div></div>
    ${allDayHtml}
    <div class="week-body"><div class="week-body-inner">${hours}<div class="vp"><div class="track cols">${cols}</div></div></div></div></div></div>`;

  const box = el.querySelector('.week-box');
  const body = el.querySelector('.week-body');
  const vp = body.querySelector('.vp');
  const hourPx = () => parseFloat(getComputedStyle(box).getPropertyValue('--hour')) || 56;
  if (scrollTop !== null) body.scrollTop = scrollTop;
  else {
    const vis = days.slice(ncol, 2 * ncol);
    const firstEv = Math.min(...evs.filter((x) => !x.top && vis.includes(Math.floor(x.a / 1440))).map((x) => x.a % 1440), 8 * 60);
    const target = hasToday ? Math.min(firstEv, Math.max(0, nowM - 120)) : firstEv;
    body.scrollTop = Math.max(0, (target / 60 - 0.5) * hourPx());
  }

  // ------------------------------------------------ balayage et molette horizontale
  const adRow = el.querySelector('.week-allday');
  /** f : avancement en pages (+1 page précédente, −1 suivante) ; dur : durée d'animation. */
  const rowTo = (f, dur) => {
    if (!adRow) return;
    f = Math.max(-1, Math.min(1, f));
    const hgt = rowH(need[1]) + (rowH(need[f > 0 ? 0 : 2]) - rowH(need[1])) * Math.abs(f);
    adRow.style.transition = dur ? `height ${dur}ms cubic-bezier(.2,.8,.2,1)` : 'none';
    adRow.style.height = hgt + 'px';
    adRow.style.borderBottomWidth = hgt > 0.5 ? '' : '0';
  };
  swipe(box, {
    tracks: () => [...box.querySelectorAll('.track')],
    width: () => vp.getBoundingClientRect().width,
    page: 1 / 3,
    base: -1,
    progress: rowTo,
    commit: (dir) => app.go(S.cursor + dir * ncol, { instant: true }),
  });
  el.slide = (dir) => {
    rowTo(-dir, 200);
    app.slideTracks(box, vp, dir, () => app.go(S.cursor + dir * ncol, { instant: true }));
  };
  box.addEventListener('wheel', (e) => onWheel(app, e), { passive: true });

  el.querySelector('.week-head .track').onclick = (e) => {
    const hd = e.target.closest('[data-day]');
    if (hd && S.view === 'week') {
      S.cursor = +hd.dataset.day;
      app.setView('days3');
    }
  };

  // seules les colonnes de la page visible servent de cibles
  const allCols = [...el.querySelectorAll('.day-col')];
  const colEls = allCols.slice(ncol, 2 * ncol);
  const colAt = (x) => colEls.find((c) => {
    const r = c.getBoundingClientRect();
    return x >= r.left && x < r.right;
  }) || (x < colEls[0].getBoundingClientRect().left ? colEls[0] : colEls[colEls.length - 1]);
  const minAt = (col, y) => ((y - col.getBoundingClientRect().top) / hourPx()) * 60;
  const snap = (m) => Math.round(m / SNAP) * SNAP;
  const place = (g, top, dur, text) => {
    g.style.top = `calc(var(--hour) * ${top / 60})`;
    g.style.height = `calc(var(--hour) * ${Math.max(dur, SNAP) / 60} - 2px)`;
    g.innerHTML = text;
  };
  const ghostEl = (color, top, dur, text) => {
    const g = h(`<div class="drag-ghost" style="--c:${esc(color)};left:1px;right:1px"></div>`);
    place(g, top, dur, text);
    return g;
  };

  // ------------------------------------------------ déplacer / redimensionner
  for (const node of el.querySelectorAll('.ev')) {
    const x = evs[+node.dataset.i];
    const e = x.e;
    const dur = x.b - x.a;
    let ghost = null;
    let grab = 0;
    let target = null;
    let newStart = null;
    draggable(node, {
      filter: (ev) => !ev.target.closest('.resize') && !e.readonly,
      click: () => app.openEditor(e),
      start: (ev, p) => {
        const col = colAt(p.x);
        grab = minAt(col, p.y) - (x.a - +col.dataset.day * 1440);
        node.classList.add('dragging');
        ghost = ghostEl(e.color, x.a % 1440, dur, esc(e.title));
        col.append(ghost);
      },
      move: (ev) => {
        autoScroll(body, ev);
        const col = colAt(ev.clientX);
        if (col !== target) {
          target = col;
          col.append(ghost);
        }
        const m = Math.max(0, Math.min(1440 - Math.min(dur, 1440), snap(minAt(col, ev.clientY) - grab)));
        newStart = +col.dataset.day * 1440 + m;
        place(ghost, m, dur, `${esc(e.title)}<small>${hm(m)} – ${hm((m + dur) % 1440)}</small>`);
      },
      end: () => {
        ghost?.remove();
        if (newStart === null || newStart === x.a) return app.render();
        app.moveEvent(e, fromAbs(newStart), fromAbs(newStart + dur));
      },
      cancel: () => {
        ghost?.remove();
        app.render();
      },
    });
    const handle = node.querySelector('.resize');
    if (handle) {
      let newEnd = null;
      draggable(handle, {
        start: () => {
          node.classList.add('dragging');
          ghost = ghostEl(e.color, x.a % 1440, dur, esc(e.title));
          node.parentElement.append(ghost);
        },
        move: (ev) => {
          autoScroll(body, ev);
          const col = node.parentElement;
          const top = x.a % 1440;
          const end = Math.max(top + SNAP, Math.min(1440, snap(minAt(col, ev.clientY))));
          newEnd = Math.floor(x.a / 1440) * 1440 + end;
          place(ghost, top, end - top, `${esc(e.title)}<small>${hm(top)} – ${hm(end % 1440)} · ${fmtDur(end - top)}</small>`);
        },
        end: () => {
          ghost?.remove();
          if (newEnd === null || newEnd === x.b) return app.render();
          app.moveEvent(e, e.start, fromAbs(newEnd));
        },
        cancel: () => {
          ghost?.remove();
          app.render();
        },
      });
    }
  }

  // ------------------------------------------------ créer
  // Souris : clic ou sélection d'un créneau. Doigt : un appui sur une case vide
  // propose « + Nouvel événement » (un second appui l'ouvre) ; aucun appui long sur
  // le vide, pour que le doigt puisse toujours faire défiler la grille.
  const isEmpty = (t, col) => t === col || t.closest('.slots') || t.classList.contains('now-line');
  let proposal = null;
  const clearProposal = () => {
    proposal?.remove();
    proposal = null;
  };
  for (const col of colEls) {
    let ghost = null;
    let a = 0;
    let b = 0;
    const day = +col.dataset.day;
    draggable(col, {
      touch: false,
      filter: (ev) => isEmpty(ev.target, col),
      click: (ev) => {
        const m = Math.min(1440 - 60, Math.floor(minAt(col, ev.clientY) / 30) * 30);
        app.openNew({ start: fromAbs(day * 1440 + m), end: fromAbs(day * 1440 + m + 60) });
      },
      start: (ev, p) => {
        a = b = Math.floor(minAt(col, p.y) / SNAP) * SNAP;
        ghost = ghostEl('var(--accent)', a, SNAP, '');
        col.append(ghost);
      },
      move: (ev) => {
        autoScroll(body, ev);
        b = Math.max(0, Math.min(1440, snap(minAt(col, ev.clientY))));
        const lo = Math.min(a, b);
        const hi = Math.max(a + SNAP, b);
        place(ghost, lo, hi - lo, `Nouvel événement<small>${hm(lo)} – ${hm(hi % 1440)}</small>`);
      },
      end: () => {
        ghost?.remove();
        const lo = Math.min(a, b);
        const hi = Math.max(a + SNAP, b);
        app.openNew({ start: fromAbs(day * 1440 + lo), end: fromAbs(day * 1440 + hi) });
      },
      cancel: () => ghost?.remove(),
    });
    col.addEventListener('click', (ev) => {
      if (ev.pointerType !== 'touch' && ev.pointerType !== 'pen') return;
      if (ev.target.closest('.slot-new')) return;
      if (!isEmpty(ev.target, col)) return;
      clearProposal();
      const m = Math.min(1440 - 60, Math.floor(minAt(col, ev.clientY) / 30) * 30);
      proposal = h(`<button class="slot-new" style="--c:var(--accent);top:calc(var(--hour) * ${m / 60});height:calc(var(--hour) - 2px)"><b>+ Nouveau</b><small>${hm(m)}</small></button>`);
      proposal.onclick = (e2) => {
        e2.stopPropagation();
        clearProposal();
        app.openNew({ start: fromAbs(day * 1440 + m), end: fromAbs(day * 1440 + m + 60) });
      };
      col.append(proposal);
    });
  }
  body.addEventListener('scroll', () => proposal && clearProposal(), { passive: true, once: false });

  // ------------------------------------------------ journée entière : clic et déplacement par jours
  const heads = [...el.querySelectorAll('.week-head .h[data-day]')].slice(ncol, 2 * ncol);
  const headAt = (px) => heads.find((hd) => {
    const r = hd.getBoundingClientRect();
    return px >= r.left && px < r.right;
  });
  for (const chip of el.querySelectorAll('.week-allday .chip')) {
    const x = evs[+chip.dataset.i];
    const e = x.e;
    let from = null;
    let to = null;
    draggable(chip, {
      filter: () => !e.readonly,
      click: () => app.openEditor(e),
      start: (ev, p) => {
        from = +(headAt(p.x)?.dataset.day ?? x.sp[0]);
        chip.classList.add('lifted');
      },
      move: (ev) => {
        const hd = headAt(ev.clientX);
        if (hd) to = +hd.dataset.day;
        chip.style.transform = `translateX(${(to ?? from) === from ? 0 : (to - from) * (vp.clientWidth / ncol)}px)`;
      },
      end: () => {
        const delta = to === null ? 0 : to - from;
        if (!delta) return app.render();
        if (e.all_day) app.moveEvent(e, ds(x.sp[0] + delta), ds(x.sp[1] + delta));
        else app.moveEvent(e, fromAbs(x.a + delta * 1440), fromAbs(x.b + delta * 1440));
      },
      cancel: () => app.render(),
    });
  }
}
