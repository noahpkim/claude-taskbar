// Snapshot -> DOM. Keyed patching so unchanged slots keep their CSS animation phase.
import type { Snapshot, UsageView } from './contract';
import { ACCESSORIES, buildLayout, folds, publishAccessories, type MiniKind, type Slot } from './layout';
import { heatStep } from './heat';
import { codexTip, meter, recentCodex } from './usage';
import { activeReaction, waitLabel } from './reactions';

const FRAMES: Record<string, [number, number]> = { // [frames, fps] from design/sprites/states.json
  asleep: [4, 2], thinking: [4, 3], typing: [4, 8], searching: [4, 4], running: [4, 8], 'needs-permission': [4, 5],
  done: [4, 6], error: [2, 2], stale: [1, 1], 'overlay-sweat': [4, 3], 'sign-done': [4, 6], 'sign-asleep': [4, 2], 'react-commit': [20, 8], 'react-push': [20, 8], 'react-tests': [20, 8],
  'mini-asleep': [2, 2], 'mini-working': [2, 4], 'mini-thinking': [3, 3], 'mini-needs-permission': [2, 5], 'mini-done': [2, 6],
};
const esc = (s: string) => s.replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]!);

/** Integer scale s = max(1, round(dpr)); CSS box = base*s/dpr so device pixels stay whole. */
export const spritePx = (base: number, dpr: number) => (base * Math.max(1, Math.round(dpr))) / dpr;

/** `file` is the PNG under sprites/ (without extension); frames/fps come from `name` (overlays share the base strip's). */
export function sprite(name: string, base: number, dpr: number, cls = '', file = name) {
  const [n, fps] = FRAMES[name];
  return `<i class="sp ${cls}" style="--px:${spritePx(base, dpr)}px;background-image:url(sprites/${file}.png);--n:${n};--fps:${fps}"></i>`;
}
/** The session's accessory as a second layer over a base sprite (same box, same animation). */
export const accessory = (acc: number, name: string, base: number, dpr: number) =>
  sprite(name, base, dpr, 'ov', `acc/${ACCESSORIES[acc]}-${name}`);

export function pipSprite(name: string, base: number, dpr: number, source: Slot['source'], heat = 0) {
  const tint = heat && name !== 'stale' ? `tint${heat}-` : '';
  const folder = source === 'codex' ? 'codex/' : tint ? 'tint/' : '';
  return sprite(name, base, dpr, '', folder + tint + name);
}

const mini = (k: MiniKind, dpr: number, acc: number | null, s: Slot, heat: number) =>
  `<span class="mw">${pipSprite(`mini-${k}`, 14, dpr, s.source, heat)}`
  + (s.ctx ? sprite(`mini-${k}`, 14, dpr, 'ov', `ctx/pack${s.ctx}-mini-${k}`) : '')
  + (acc == null ? '' : accessory(acc, `mini-${k}`, 14, dpr)) + '</span>';

function meterHtml(u: UsageView, hideReset: boolean, now: number) {
  const m = meter(u, now);
  if (m.na) return `<div class="use na" title="${esc(m.tip)}">${hideReset ? 'N/A' : `usage unavailable<small>${esc(m.line2)}</small>`}</div>`;
  return `<div class="use" title="${esc(m.tip)}"><span class="v ${m.level}">${m.pct}%</span><span class="k">5h</span><div class="bar ${m.level}"><b style="width:${m.pct}%"></b></div>${hideReset ? '' : m.soon ? `<span class="r soon">runs out ~${m.soon}</span>` : m.reset ? `<span class="r">resets ${m.reset}</span>` : ''}</div>`;
}

/** Layers of a main sprite: tinted base, context backpack, accessory, sweat, pant, flame. */
const PANT_STATES = new Set(['asleep', 'done', 'error', 'needs-permission', 'running', 'searching', 'thinking', 'typing']);
function mainSprite(s: Slot, acc: number | null, o: { dpr: number; heat: number; react: string | null }) {
  const { dpr, heat } = o, st = s.state;
  const base = pipSprite(st, 24, dpr, s.source, heat);
  const pack = s.ctx ? sprite(st, 24, dpr, 'ov', `ctx/pack${s.ctx}-${st}`) : '';
  const hat = acc == null ? '' : accessory(acc, st, 24, dpr);
  const sign = s.unseen ? sprite(`sign-${st}`, 24, dpr, 'ov', `seen/sign-${st}`) : '';
  const sweat = heat >= 2 || s.sweat ? sprite('overlay-sweat', 24, dpr, 'ov') : '';
  const pant = heat === 3 && PANT_STATES.has(st) ? sprite(st, 24, dpr, 'ov', `pant/pant-${st}`) : '';
  const flame = s.hot ? `<i class="fl" style="--px:${spritePx(8, dpr)}px;--h:${spritePx(9, dpr)}px;background-image:url(sprites/flame.png);--n:3;--fps:4"></i>` : '';
  const fx = o.react ? sprite(`react-${o.react}`, 24, dpr, 'ov once', `react/react-${o.react}`) : '';
  const body = base + pack + hat + sign + sweat + pant;
  // the tests hop moves every layer but the confetti
  return (o.react === 'tests' ? `<span class="hop" style="--px:${spritePx(24, dpr)}px;--k:${spritePx(24, dpr) / 24}">${body}</span>` : body) + fx + flame;
}

function slotHtml(s: Slot, o: { foldMinis: boolean; dpr: number; heat: number; now: number; hideTimer: boolean; react: string | null }) {
  const acc = s.id ? s.acc : null; // the empty placeholder wears nothing
  const m = (k: MiniKind) => mini(k, o.dpr, acc, s, o.heat);
  const dot = s.childDot ? '<i class="dot"></i>' : '';
  const wait = o.hideTimer ? '' : waitLabel(s.waitingSinceMs, o.now);
  const minis = !s.miniCount ? '' : folds(s.miniCount, o.foldMinis) ? `<span class="badge" title="${s.miniCount} subagents">${m('working')}${s.miniCount}</span>` : `<div class="minis">${s.minis.map(m).join('')}</div>`;
  return `<div class="ag${s.chip ? ' need' : ''}${wait ? ' hasw' : ''}" style="width:${s.width}px" data-id="${esc(s.id)}"${s.id ? '' : ' title="No sessions running"'}><div class="row1"><div class="pw">${mainSprite(s, acc, o)}${dot}</div>${minis}</div>${wait ? `<span class="wt">${wait}</span>` : ''}</div>`;
}

const cache = new Map<string, { el: HTMLElement; html: string }>();
function patch(parent: HTMLElement, items: { key: string; html: string }[]) {
  const keep = new Set(items.map(i => i.key));
  for (const [k, v] of cache) if (k.startsWith(parent.id + ':') && !keep.has(k.slice(parent.id.length + 1))) { v.el.remove(); cache.delete(k); }
  items.forEach((it, idx) => {
    const ck = `${parent.id}:${it.key}`; let c = cache.get(ck);
    if (!c || c.html !== it.html) {
      const t = document.createElement('template'); t.innerHTML = it.html;
      const el = t.content.firstElementChild as HTMLElement;
      c?.el.replaceWith(el); c = { el, html: it.html }; cache.set(ck, c);
    }
    if (parent.children[idx] !== c.el) parent.insertBefore(c.el, parent.children[idx] ?? null);
  });
}

let prevOrder: string[] = [];
let prevAcc: Map<string, number> | undefined;
/** Draws the strip and returns its content width in logical px. */
const seenReact = new Map<string, number>();
export function render(snap: Snapshot, root: HTMLElement, now = Date.now(), warnPct = 80, accOverrides: Record<string, string> = {}) {
  const dpr = window.devicePixelRatio || 1;
  const lay = buildLayout(snap, prevOrder, prevAcc, accOverrides, now);
  prevAcc = lay.accs;
  publishAccessories(lay.accs);
  prevOrder = lay.slots.map(s => s.id);
  document.documentElement.dataset.theme = snap.theme;
  root.style.width = `${lay.width}px`;
  root.classList.toggle('compact', lay.hideReset);
  root.classList.toggle('paused', !snap.visible);
  const meterEl = root.querySelector<HTMLElement>('#meter')!, agents = root.querySelector<HTMLElement>('#agents')!;
  const codex = recentCodex(snap, now);
  const meters = [{ key: 'm', html: meterHtml(snap.usage, lay.hideReset, now) }];
  if (lay.showCodex && codex) {
    const pct = codex.fiveHour?.pct;
    meters.push({ key: 'codex', html: `<div class="use codex" title="${esc(codexTip(codex, now))}"><small>Codex</small><span class="v">${pct == null ? 'N/A' : pct + '%'}</span><div class="bar"><b style="width:${pct ?? 0}%"></b></div></div>` });
  }
  patch(meterEl, meters);
  const heat = heatStep(snap.usage, warnPct), codexHeat = codex ? heatStep(codex, warnPct) : 0;
  const o = { foldMinis: lay.foldMinis, dpr, now, hideTimer: lay.hideTimer };
  // a reaction is recorded even when not drawn, so it can't pop up later when the amber clears
  const react = (s: Slot) => { const k = activeReaction(seenReact, s.id, s.reaction, now); return k && !s.chip && !s.unseen ? k : null; };
  patch(agents, [
    ...lay.slots.map(s => ({ key: s.id || 'empty', html: slotHtml(s, { ...o, heat: s.source === 'codex' ? codexHeat : heat, react: react(s) }) })),
    ...(lay.more ? [{ key: 'more', html: `<div class="more${lay.more.needsYou ? ' need' : ''}">+${lay.more.count}</div>` }] : []),
  ]);
  return lay.width;
}
