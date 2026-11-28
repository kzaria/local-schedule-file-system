// Balayage horizontal au doigt : le contenu suit le doigt, puis glisse vers la page voisine.
//
// Principe : la zone porte `touch-action: pan-y`. Le navigateur garde le défilement
// vertical (fluide, sur le compositeur) ; un geste horizontal ne déclenche aucun
// défilement natif, donc les événements pointeur continuent d'arriver ici sans
// écouteur bloquant. Un geste d'abord vertical est abandonné tout de suite.

const LOCK = 8; // px avant de décider l'axe du geste
const RATIO = 1.15; // |dx| doit dépasser |dy| × RATIO pour être horizontal
const COMMIT = 0.22; // fraction de largeur à dépasser pour changer de page
const FLICK = 0.45; // px/ms : un geste vif suffit, même court
const DUR = 230; // ms de l'animation de fin

/**
 * @param {HTMLElement} zone   élément qui reçoit le geste
 * @param {object} o
 * @param {() => HTMLElement[]} o.tracks  éléments déplacés ensemble (transform)
 * @param {() => number} o.width          largeur d'une page en px
 * @param {(dir: number) => boolean} [o.can]  la page dans cette direction existe-t-elle ?
 * @param {(dir: number) => void} o.commit    appelé à la fin de l'animation (dir = +1 suivant, -1 précédent)
 * @param {number|(() => number)} [o.base]  décalage de repos en pages (−1 pour une piste à 3 pages centrée)
 * @param {() => boolean} [o.enabled]  le balayage est-il actif (ex. seulement sur téléphone) ?
 * @param {boolean} [o.peek] sans pages voisines rendues : le contenu suit le doigt avec un fondu
 * @param {number} [o.page] largeur d'une page en fraction de la piste (ex. 1/3) : le décalage est
 *   alors posé en % de chaque piste, exact au sous-pixel même si les pistes n'ont pas la même largeur
 * @param {(f: number, dur: number) => void} [o.progress] avancement en pages (+1 = page précédente
 *   entièrement visible, −1 = suivante), avec la durée d'animation (0 = suit le doigt)
 */
export function swipe(zone, o) {
  const baseOf = () => (typeof o.base === 'function' ? o.base() : o.base ?? 0);
  let base = 0;
  let st = null;

  const set = (px, anim) => {
    if (o.progress) o.progress(px === null ? 0 : px / o.width() - base, anim ? DUR : 0);
    for (const t of o.tracks()) {
      t.style.transition = anim ? `transform ${DUR}ms cubic-bezier(.2,.8,.2,1), opacity ${DUR}ms` : 'none';
      t.style.transform = px === null ? '' : o.page ? `translate3d(${(px / o.width()) * o.page * 100}%,0,0)` : `translate3d(${px}px,0,0)`;
      if (o.peek) t.style.opacity = px === null ? '' : String(Math.max(0.25, 1 - Math.abs(px - base * o.width()) / o.width()));
    }
  };

  zone.addEventListener('pointerdown', (e) => {
    if (e.pointerType === 'mouse' || !e.isPrimary || zone.dataset.swiping || (o.enabled && !o.enabled())) return;
    base = baseOf();
    st = { x: e.clientX, y: e.clientY, id: e.pointerId, axis: null, w: o.width(), hist: [[e.timeStamp, e.clientX]] };
  });

  zone.addEventListener('pointermove', (e) => {
    if (!st || e.pointerId !== st.id) return;
    const dx = e.clientX - st.x;
    const dy = e.clientY - st.y;
    if (!st.axis) {
      if (Math.abs(dx) < LOCK && Math.abs(dy) < LOCK) return;
      // un appui long a déjà commencé un glisser-déposer : ne pas balayer
      if (document.body.dataset.dragging) {
        st = null;
        return;
      }
      st.axis = Math.abs(dx) > Math.abs(dy) * RATIO ? 'x' : 'y';
      if (st.axis === 'y') {
        st = null;
        return;
      }
      zone.dataset.swiping = '1';
      document.body.dataset.swiping = '1';
      try {
        zone.setPointerCapture(e.pointerId);
      } catch (err) {}
    }
    st.hist.push([e.timeStamp, e.clientX]);
    if (st.hist.length > 6) st.hist.shift();
    let d = dx;
    const dir = d < 0 ? 1 : -1;
    if (o.can && !o.can(dir)) d = d / 3; // résistance au bord
    set(base * st.w + d, false);
  });

  const finish = (e, cancelled) => {
    if (!st || e.pointerId !== st.id) return;
    const s = st;
    st = null;
    if (s.axis !== 'x') return;
    const dx = e.clientX - s.x;
    const [t0, x0] = s.hist[0];
    const v = (e.clientX - x0) / Math.max(1, e.timeStamp - t0);
    const dir = dx < 0 ? 1 : -1;
    const go = !cancelled && (!o.can || o.can(dir)) && (Math.abs(dx) > s.w * COMMIT || (Math.abs(v) > FLICK && Math.sign(v) === Math.sign(dx) && Math.abs(dx) > 24));
    const done = () => {
      delete zone.dataset.swiping;
      delete document.body.dataset.swiping;
    };
    if (!go) {
      set(base * s.w, true);
      setTimeout(() => {
        set(null, false);
        done();
      }, DUR);
      return;
    }
    set((base - dir) * s.w, true);
    setTimeout(() => {
      done();
      // la nouvelle page est rendue à la position de repos ; on nettoie ensuite
      Promise.resolve(o.commit(dir)).finally(() => set(null, false));
    }, DUR);
  };
  zone.addEventListener('pointerup', (e) => finish(e, false));
  zone.addEventListener('pointercancel', (e) => finish(e, true));
  // un clic qui suit un balayage ne doit rien ouvrir
  zone.addEventListener('click', (e) => {
    if (zone.dataset.swiping) {
      e.stopPropagation();
      e.preventDefault();
    }
  }, true);
}

/**
 * Animation de changement de page sans geste (flèches, clavier, molette) :
 * fait glisser `el` hors de l'écran puis appelle `then`.
 */
export function slideOut(el, dir, then) {
  if (!el || matchMedia('(prefers-reduced-motion: reduce)').matches) return then();
  el.style.transition = 'transform 140ms ease-in, opacity 140ms ease-in';
  el.style.transform = `translate3d(${-dir * 18}%,0,0)`;
  el.style.opacity = '0';
  setTimeout(then, 130);
}
