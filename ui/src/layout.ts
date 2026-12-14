// Pure layout: urgency order, stable slots, 5-slot cut, "+N", collapse order (c1..c4).
import { recentCodex } from './usage';
import { ctxStage } from './heat';
import { waitLabel } from './reactions';
import type { AgentState, MeterStyle, SessionView, Snapshot, SubagentView } from './contract';

export const MAX_SLOTS = 5;
export type MiniKind = 'asleep' | 'working' | 'thinking' | 'needs-permission' | 'done';
export interface Slot { source: SessionView['source']; id: string; project: string; caption?: string; acc: number; ctx: number; bat: 0 | 1 | 2 | 3; hot: boolean; state: AgentState; chip: boolean; amber: boolean; minis: MiniKind[]; miniCount: number; childDot: boolean; sweat: boolean; unseen: boolean; waitingSinceMs: number | null; reaction: SessionView['reaction']; width: number }
export interface Layout {
  slots: Slot[]; more: { count: number; needsYou: boolean } | null;
  showCodex: boolean; foldMinis: boolean; hideReset: boolean; hideTimer: boolean; meterOnly: boolean; width: number; accs: Map<string, number>;
}

const RANK: Record<AgentState, number> = {
  'needs-permission': 0, error: 1, typing: 2, searching: 2, running: 2, thinking: 3, done: 4, asleep: 5, stale: 6,
};
/** Robot battery stage: 70-89 = 1, 90-97 = 2, 98+ = 3; none below 70 or unknown. */
export const batStage = (pct: number | null): 0 | 1 | 2 | 3 => (pct == null || pct < 70 ? 0 : pct < 90 ? 1 : pct < 98 ? 2 : 3);
export const miniKind = (s: AgentState): MiniKind =>
  s === 'typing' || s === 'searching' || s === 'running' ? 'working'
  : s === 'thinking' || s === 'needs-permission' || s === 'done' ? s : 'asleep';

/** Stable order: sessions keep their previous slot, new ones join on the right in start order.
 *  (Sorting by state made Pips swap places on every state change.) */
export function order(sessions: SessionView[], prev: string[] = []): SessionView[] {
  const pos = (id: string) => { const i = prev.indexOf(id); return i < 0 ? Infinity : i; };
  return [...sessions].sort((a, b) => (pos(a.id) - pos(b.id)) || (a.startedAtMs - b.startedAtMs));
}

/** Strip meter width per style (design STYLE.md "Meter styles"): A lanes 84, C rings 32/88, D pill 84+24; the reset chip (8 + 44) only in A/D at 70%+. */
export const RESET_CHIP = 52;
export function meterWidth(style: MeterStyle, codex: boolean, reset: boolean): number {
  return style === 'c' ? (codex ? 88 : 32) : (style === 'd' ? 108 : 84) + (reset ? RESET_CHIP : 0);
}
const PAD = 12, GAP = 16, SLOT_GAP = 10, MORE = 28, BADGE = 24, SLOT_PAD = 8, MINI_GAP = 2;
/** A single subagent always shows its own mini; the count badge is for two or more. */
export const folds = (miniCount: number, foldMinis: boolean) => foldMinis && miniCount >= 2;

// order from design/sprites/accessories.json (overlay files in sprites/acc/<name>-<state>.png)
export const ACCESSORIES = ['cap', 'headphones', 'glasses', 'bow', 'beanie', 'crown'] as const;
const preferredAccessory = (folder: string) => {
  let h = 5381;
  for (const ch of folder.toLowerCase()) h = (Math.imul(h, 33) + ch.codePointAt(0)!) >>> 0;
  return h % ACCESSORIES.length;
};

/**
 * Accessory per project: the folder-name hash's preferred one, or the next free one if another project already holds it.
 * A project keeps its accessory while it has a session, and its sessions share it. Sessions are taken in start order.
 */
export function assignAccessories(sessions: SessionView[], prev: Map<string, number> = new Map(), overrides: Record<string, string> = {}): Map<string, number> {
  const live = new Set(sessions.map(s => s.project));
  const pinned = new Map<string, number>();
  for (const [p, name] of Object.entries(overrides)) {
    const i = (ACCESSORIES as readonly string[]).indexOf(name);
    if (i >= 0 && live.has(p)) pinned.set(p, i);
  }
  const reserved = new Set(pinned.values()); // auto picks stay off every accessory a live project chose
  const out = new Map([...prev].filter(([p, i]) => live.has(p) && !pinned.has(p) && !reserved.has(i)));
  for (const [p, i] of pinned) out.set(p, i);
  for (const s of [...sessions].sort((x, y) => x.startedAtMs - y.startedAtMs)) {
    if (out.has(s.project)) continue;
    const taken = new Set([...out.values(), ...reserved]);
    let h = preferredAccessory(s.project);
    for (let i = 0; i < ACCESSORIES.length && taken.has(h); i++) h = (h + 1) % ACCESSORIES.length; // more than 6 projects: share the preferred one
    out.set(s.project, h);
  }
  return out;
}

function baseWidth(s: { id: string; miniCount: number }, foldMinis: boolean) {
  if (!s.id) return 24 + SLOT_PAD; // empty state: sprite only
  const minis = s.miniCount === 0 ? 0 : MINI_GAP + (folds(s.miniCount, foldMinis) ? BADGE : s.miniCount === 1 ? 14 : 28);
  return SLOT_PAD + 24 + minis;
}

/** Estimated hover card height in px (the window is sized from this; the card page is fixed-width). */
export function cardHeight(s: SessionView): number {
  const subs = Math.min(s.subagents.length, 6);
  return 24 + 18 + 24 + 38 + (s.burnShare == null ? 0 : 20) + (subs ? 19 + 22 * subs : 0) + 24 + 2;
}

/** The strip owns accessory assignment and publishes it so the card window shows the same icon. */
const ACC_KEY = 'projectAccessories';
export const publishAccessories = (m: Map<string, number>, on = true) => { try { localStorage.setItem(ACC_KEY, JSON.stringify([...m])); localStorage.setItem(ACC_KEY + 'On', String(on)); } catch { /* storage unavailable: card falls back to its own assignment */ } };
/** Whether the strip draws accessories (the card shows the icon only then); unknown = yes. */
export const accessoriesShown = () => { try { return localStorage.getItem(ACC_KEY + 'On') !== 'false'; } catch { return true; } };
export function sharedAccessory(sessions: SessionView[], project: string): number {
  try { const m = new Map<string, number>(JSON.parse(localStorage.getItem(ACC_KEY) ?? '[]')); if (m.has(project)) return m.get(project)!; } catch { /* fall through */ }
  return assignAccessories(sessions).get(project) ?? 0;
}

export function buildLayout(snap: Snapshot, prev: string[] = [], prevAcc?: Map<string, number>, overrides: Record<string, string> = {}, now = Date.now(), style: MeterStyle = 'a', measureName?: (name: string) => number): Layout {
  const sorted = order(snap.sessions, prev);
  const accs = assignAccessories(snap.sessions, prevAcc, overrides);
  const toSlot = (s: SessionView): Slot => ({
    source: s.source, id: s.id, project: s.project, acc: accs.get(s.project) ?? 0, ctx: ctxStage(s.contextPct), bat: batStage(s.contextPct), hot: s.burnHot, state: s.state, chip: s.state === 'needs-permission',
    amber: s.state === 'needs-permission' || s.childNeedsYou,
    minis: s.subagents.slice(0, 4).map((a: SubagentView) => miniKind(a.state)), miniCount: s.subagents.length,
    childDot: s.childNeedsYou && s.state !== 'needs-permission',
    sweat: snap.sweat && ['typing', 'searching', 'running', 'thinking'].includes(s.state),
    unseen: s.unseenDone && (s.state === 'done' || s.state === 'asleep'), waitingSinceMs: s.state === 'needs-permission' ? s.waitingSinceMs : null, reaction: s.reaction, width: 32,
  });
  const empty: Slot = { source: 'claude', id: '', project: '', acc: 0, ctx: 0, bat: 0, hot: false, state: 'asleep', chip: false, amber: false, minis: [], miniCount: 0, childDot: false, sweat: false, unseen: false, waitingSinceMs: null, reaction: null, width: 32 };
  const all = sorted.length ? sorted.map(toSlot) : [empty];
  const codex = recentCodex(snap, now);
  const lastMeterStep = 3;
  const wantReset = (snap.usage.fiveHour?.pct ?? 0) >= 70 && !!snap.usage.fiveHour?.resetsAtMs; // reset text is only shown from 70%
  const meterW = (hideReset: boolean) => meterWidth(style, !!codex, wantReset && !hideReset);
  let shown = Math.min(MAX_SLOTS, all.length);
  for (let step = 0; ; step++) {
    const foldMinis = step >= 2, hideReset = step >= 3;
    const showCodex = !!codex; // a lane/ring inside the meter, no extra width in A/D
    if (step > lastMeterStep) shown--; // c4: fold lowest urgency into +N
    // urgency only picks WHICH slots stay visible (needs-you never folds into +N); they keep their stable order
    const urg = (s: Slot) => (s.amber ? -1 : RANK[s.state]);
    const keep = new Set([...all.keys()].sort((i, j) => urg(all[i]) - urg(all[j]) || i - j).slice(0, Math.max(shown, 1)));
    const vis = all.filter((_, i) => keep.has(i));
    const slots: Slot[] = vis.map(s => ({ ...s, width: baseWidth(s, foldMinis) }));
    // c1: drop the whole caption row before folding minis. A wait timer owns that row.
    if (step === 0 && measureName && slots.every(s => s.id && s.project && !waitLabel(s.waitingSinceMs, now)
        && measureName(s.project) <= Math.max(58, s.width) - SLOT_PAD)) {
      for (const s of slots) { s.caption = s.project; s.width = Math.max(58, s.width); }
    }
    const hidden = all.filter((_, i) => !keep.has(i));
    const more = hidden.length ? { count: hidden.length, needsYou: hidden.some(s => s.amber) } : null;
    const contentWidth = PAD + meterW(hideReset) + GAP + slots.reduce((w, s) => w + s.width, 0)
      + SLOT_GAP * (slots.length - 1);
    const width = contentWidth + (more ? SLOT_GAP + MORE : 0);
    if (width <= snap.budgetPx) return { showCodex, slots, more, foldMinis, hideReset, hideTimer: hideReset, meterOnly: false, width, accs };
    if (step >= lastMeterStep && slots.length === 1) {
      // Keep the last Pip until even dropping the overflow chip won't make room.
      if (contentWidth <= snap.budgetPx) {
        return { showCodex, slots, more: null, foldMinis, hideReset, hideTimer: true, meterOnly: false, width: contentWidth, accs };
      }
      const full = PAD + meterW(false) <= snap.budgetPx;
      return { showCodex, slots: [], more: null, foldMinis, hideReset: !full, hideTimer: true, meterOnly: true, width: full ? PAD + meterW(false) : Math.min(PAD + meterW(true), snap.budgetPx), accs };
    }
  }
}
export const STATS_CARD = { width: 300, height: 304 };
