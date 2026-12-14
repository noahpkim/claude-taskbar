// Snapshot -> DOM. Keyed patching so unchanged slots keep their CSS animation phase.
import type { MeterStyle, Snapshot, SubagentView } from './contract';
import { ACCESSORIES, buildLayout, folds, miniKind, publishAccessories, publishHidden, type Slot } from './layout';
import { heatStep } from './heat';
import { meterModel, recentCodex, type Lane } from './usage';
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

// minis and drones never wear decorations (accessory, pack, flame)
export function miniSprite(a: SubagentView, parent: Slot['source'], dpr: number, heat = 0, codexHeat = 0) {
  const source = a.type.startsWith('gpt') ? 'codex' : parent;
  return pipSprite(`mini-${miniKind(a.state)}`, 14, dpr, source, source === 'codex' ? codexHeat : heat);
}

const RING_R = 11, RING_C = 2 * Math.PI * RING_R;
const shown = (l: Lane) => l.pct == null ? null : Math.min(l.pct, 100);
// each provider carries its own number, coloured as its legend
const pctHtml = (l: Lane) => `<span class="num ${l.kind === 'codex' ? 'cx' : 'claude'}"><b>${shown(l) ?? '--'}</b>${l.pct == null ? '' : '<i>%</i>'}</span>`;
const barHtml = (l: Lane) => `<span class="bar ${l.kind}"><b style="width:${shown(l) ?? 0}%"></b></span>`;
const blocksHtml = (l: Lane) => `<span class="blk ${l.kind}">${Array.from({ length: 10 }, (_, i) => `<i${i < Math.round((shown(l) ?? 0) / 10) ? ' class="on"' : ''}></i>`).join('')}</span>`;
const ringHtml = (l: Lane) => `<svg class="ring${l.stale ? ' stale' : ''}" width="28" height="28" viewBox="0 0 28 28"><circle class="tr" cx="14" cy="14" r="${RING_R}"/>`
  + `<circle class="fl ${l.kind}" cx="14" cy="14" r="${RING_R}" stroke-dasharray="${((shown(l) ?? 0) / 100) * RING_C} ${RING_C}" transform="rotate(-90 14 14)"/>`
  + `<text x="14" y="14.5" text-anchor="middle" dominant-baseline="central">${shown(l) ?? '--'}</text></svg>`;

/** a Readout, b Blocks, c Twin rings, d Split pill. The reset countdown follows the provider that is running out. */
export function meterHtml(snap: Snapshot, style: string, hideReset: boolean, now: number) {
  const m = meterModel(snap, now);
  const cls = `use ${style}${style !== 'c' && m.stale ? ' stale' : ''}${m.big == null ? ' na' : ''}`;
  const tip = `title="${esc(m.tip)}"`;
  const hot = hideReset || !m.chip ? undefined : m.lanes.find(l => l.pct === m.big && l.kind === 'claude') ?? m.lanes.find(l => l.pct === m.big);
  const rs = hot ? `<span class="rs">${m.chip}</span>` : '';
  const ln = (l: Lane, body: string) => `<span class="ln${l.stale ? ' stale' : ''}">${body}</span>`;
  if (style === 'c') return `<div class="${cls}" ${tip}>${m.lanes.map(ringHtml).join('')}${rs}</div>`;
  if (style === 'd') return `<div class="${cls}" ${tip}>${m.lanes.map(l => ln(l, pctHtml(l) + barHtml(l))).join('')}${rs}</div>`;
  const track = style === 'b' ? blocksHtml : barHtml;
  return `<div class="${cls}" ${tip}><div class="lanes">${m.lanes.map(l => ln(l, pctHtml(l) + track(l) + (l === hot ? rs : ''))).join('')}</div></div>`;
}

const badges = {
  need: { label: 'Needs permission', path: 'M5 2h2v5H5zM5 8h2v2H5z' },
  error: { label: 'Error', path: 'M2 3h2v1h1v1h2V4h1V3h2v2H9v1H8v1h1v1h1v2H8V9H7V8H5v1H4v1H2V8h1V7h1V6H3V5H2z' },
  done: { label: 'Done', path: 'M2 6h2v1h1V6h1V5h1V4h1V3h2v2H9v1H8v1H7v1H6v1H4V8H3V7H2z' },
};
const badgeKind = (s: Slot) => s.chip ? 'need' : s.state === 'error' || s.state === 'done' ? s.state : '';

/** Keep usage cues off badged sprites. Robots have steam in their tint instead of sweat and panting. */
export function mainSprite(s: Slot, acc: number | null, o: { dpr: number; heat: number; react: string | null; usagePct: number }) {
  const { dpr } = o, st = s.state, robot = s.source === 'codex';
  const usage = !badgeKind(s), heat = usage ? o.heat : 0;
  const base = pipSprite(st, 24, dpr, s.source, heat);
  const flameOn = usage && !robot && s.hot && o.usagePct >= 90;
  const packN = robot ? s.bat : s.ctx >= 2 ? s.ctx : 0; // Pip: stages 2-3 are the 70%+ ones
  const pack = usage && !flameOn && packN && st !== 'stale' ? sprite(st, 24, dpr, 'ov', `${robot ? 'codex/ctx' : 'ctx'}/pack${packN}-${st}`) : '';
  const hat = !robot && !s.chip && !flameOn && !pack && acc != null ? accessory(acc, st, 24, dpr) : '';
  const sign = s.unseen ? sprite(`sign-${st}`, 24, dpr, 'ov', `seen/sign-${st}`) : '';
  const sweat = usage && !robot && (heat >= 2 || s.sweat) ? sprite('overlay-sweat', 24, dpr, 'ov') : '';
  const pant = !robot && heat === 3 && st !== 'stale' ? sprite(st, 24, dpr, 'ov', `pant/pant-${st}`) : '';
  const flame = flameOn ? `<i class="fl" style="--px:${spritePx(8, dpr)}px;--h:${spritePx(9, dpr)}px;background-image:url(sprites/flame.png);--n:3;--fps:4"></i>` : '';
  const fx = o.react ? sprite(`react-${o.react}`, 24, dpr, 'ov once', `react/react-${o.react}`) : '';
  const body = base + pack + hat + sign + sweat + pant;
  // the tests hop moves every layer but the confetti
  return (o.react === 'tests' ? `<span class="hop" style="--px:${spritePx(24, dpr)}px;--k:${spritePx(24, dpr) / 24}">${body}</span>` : body) + fx + flame;
}

/** Session id -> time until which its slot shows the focus-failure caption. */
export const focusFailed = new Map<string, number>();

export function slotHtml(s: Slot, o: { foldMinis: boolean; dpr: number; heat: number; codexHeat: number; now: number; hideTimer: boolean; react: string | null; accOn: boolean; usagePct: number }) {
  const acc = s.id && o.accOn ? s.acc : null; // the empty placeholder wears nothing; none when the setting is off
  const kind = badgeKind(s);
  const badge = kind ? `<svg class="state-badge" role="img" aria-label="${badges[kind].label}" viewBox="0 0 12 12"><path d="${badges[kind].path}"/></svg>` : '';
  const heat = kind ? 0 : o.heat, codexHeat = kind ? 0 : o.codexHeat;
  const wrap = (sprite: string) => `<span class="mw">${sprite}</span>`;
  const dot = s.childDot ? '<i class="dot"></i>' : '';
  const wait = o.hideTimer ? '' : waitLabel(s.waitingSinceMs, o.now);
  const failed = s.id && o.now < (focusFailed.get(s.id) ?? 0) ? `<span class="wt fail">Terminal not found</span>` : '';
  const caption = s.caption ? `<span class="caption">${esc(s.caption)}</span>` : '';
  const minis = !s.miniCount ? '' : folds(s.miniCount, o.foldMinis)
    ? `<span class="badge" title="${s.miniCount} subagents">${wrap(pipSprite('mini-working', 14, o.dpr, s.source, heat))}${s.miniCount}</span>`
    : `<div class="minis">${s.minis.map(a => wrap(miniSprite(a, s.source, o.dpr, heat, codexHeat))).join('')}</div>`;
  return `<div class="ag${kind ? ' ' + kind : ''}" style="width:${s.width}px" data-id="${esc(s.id)}"${s.id ? '' : ' title="No sessions running"'}><div class="row1"><div class="pw">${mainSprite(s, acc, o)}${badge}${dot}</div>${minis}</div>${failed || (wait ? `<span class="wt">${wait}</span>` : caption)}</div>`;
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
let names: CanvasRenderingContext2D | null | undefined;
/** Draws the strip and returns its content width in logical px. */
const seenReact = new Map<string, number>();
export function render(snap: Snapshot, root: HTMLElement, now = Date.now(), warnPct = 80, accOverrides: Record<string, string> = {}, accOn = false, style = 'a') {
  const dpr = window.devicePixelRatio || 1;
  document.documentElement.dataset.theme = snap.theme;
  document.documentElement.dataset.meter = style;
  if (names === undefined) names = document.createElement('canvas').getContext('2d');
  if (names) names.font = getComputedStyle(root).font;
  const lay = buildLayout(snap, prevOrder, prevAcc, accOverrides, now, style as MeterStyle,
    name => names?.measureText(name).width ?? Infinity);
  prevAcc = lay.accs;
  publishAccessories(lay.accs, accOn);
  prevOrder = lay.slots.map(s => s.id);
  const shownIds = new Set(lay.slots.map(s => s.id));
  publishHidden(snap.sessions.filter(s => !shownIds.has(s.id)).map(s => s.id));
  root.style.width = `${lay.width}px`;
  root.classList.toggle('paused', !snap.visible);
  const meterEl = root.querySelector<HTMLElement>('#meter')!, agents = root.querySelector<HTMLElement>('#agents')!;
  const codex = recentCodex(snap, now);
  const meters = [{ key: 'm', html: meterHtml(snap, style, lay.hideReset, now) }];
  patch(meterEl, lay.hideMeter ? [] : meters);
  const heat = heatStep(snap.usage, warnPct), codexHeat = codex ? heatStep(codex, warnPct) : 0;
  const usagePct = Math.max(snap.usage.fiveHour?.pct ?? 0, snap.usage.sevenDay?.pct ?? 0);
  const o = { accOn, usagePct, codexHeat, foldMinis: lay.foldMinis, dpr, now, hideTimer: lay.hideTimer };
  // a reaction is recorded even when not drawn, so it can't pop up later when the amber clears
  const react = (s: Slot) => { const k = activeReaction(seenReact, s.id, s.reaction, now); return k && !s.chip && !s.unseen ? k : null; };
  patch(agents, [
    ...lay.slots.map(s => ({ key: s.id || 'empty', html: slotHtml(s, { ...o, heat: s.source === 'codex' ? codexHeat : heat, react: react(s) }) })),
    ...(lay.more ? [{ key: 'more', html: `<div class="more${lay.more.needsYou ? ' need' : ''}" data-n="${lay.more.count}" title="${lay.more.needsYou ? `${lay.more.needsYou} need you` : 'Show hidden sessions'}">+${lay.more.count}</div>` }] : []),
  ]);
  return lay.width;
}
