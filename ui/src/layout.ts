// Pure layout: urgency order, stable slots, 5-slot cut, "+N", collapse order.
import { meterWindows } from './usage';
import { ctxStage } from './heat';
import type { AgentState, MeterStyle, SessionView, Show, Snapshot, SubagentView } from './contract';

export const MAX_SLOTS = 5;
export type MiniKind = 'asleep' | 'working' | 'thinking' | 'needs-permission' | 'done';
export interface Slot { source: SessionView['source']; id: string; acc: number; ctx: number; bat: 0 | 1 | 2 | 3; hot: boolean; state: AgentState; chip: boolean; amber: boolean; minis: SubagentView[]; miniCount: number; childDot: boolean; sweat: boolean; unseen: boolean; waitingSinceMs: number | null; reaction: SessionView['reaction']; width: number }
export interface Layout {
  slots: Slot[]; more: { count: number; needsYou: number } | null; hideMeter: boolean;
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

/** Readout and Blocks stack one row per provider; Rings and Pill sit side by side. Matches strip.css. */
export const RESET_CHIP = 44;
export function meterWidth(style: MeterStyle, codex: boolean, reset: boolean): number {
  const base = { a: 70, b: 83, c: codex ? 64 : 28, d: codex ? 96 : 48 }[style];
  return base + (reset ? RESET_CHIP : 0);
}
const PAD = 12, GAP = 16, SLOT_GAP = 10, MORE = 28, SLOT_PAD = 8, MINI_GAP = 2;
const PIP_INSET = SLOT_PAD / 2 + 2; // transparent edge of the usual 24px poses

export function miniSize(a: SubagentView, parent: Slot['source']) {
  if (parent === 'codex' || a.type.startsWith('gpt')) return 14;
  const model = a.model?.toLowerCase().split(/[^a-z]+/);
  return model?.includes('haiku') ? 10 : model?.includes('opus') ? 18 : 14;
}

const minisWidth = (s: Slot) => s.minis.reduce((w, a) => w + miniSize(a, s.source), 0);
const badgeWidth = (count: number) => 18 + 7 * String(count).length; // sprite, gap, padding and tabular digits
/** A pair of small minis can be narrower than its badge. */
export const folds = (s: Slot, foldMinis: boolean) => foldMinis && s.miniCount >= 2 && minisWidth(s) > badgeWidth(s.miniCount);

// order from design/sprites/accessories.json (overlay files in sprites/acc/<name>-<state>.png)
export const ACCESSORIES = ['cap', 'headphones', 'glasses', 'bow', 'beanie', 'crown', 'partyhat', 'propeller', 'chefhat', 'catears', 'flower', 'bandana'] as const;
const preferredAccessory = (folder: string) => {
  let h = 5381;
  for (const ch of folder.toLowerCase()) h = (Math.imul(h, 33) + ch.codePointAt(0)!) >>> 0;
  return h % ACCESSORIES.length;
};

// Only temporary labels ("#1 / home") contain a slash. Keep the key stable across home/root changes.
export const accessoryKey = (s: SessionView) => s.project.includes('/') ? `/${s.startedAtMs}/${s.id}` : s.project;

/**
 * Accessory per project: the folder-name hash's preferred one, or the next free one if another project already holds it.
 * A project keeps its accessory while it has a session, and its sessions share it. Sessions are taken in start order.
 */
export function assignAccessories(sessions: SessionView[], prev: Map<string, number> = new Map(), overrides: Record<string, string> = {}): Map<string, number> {
  const live = new Set(order(sessions).map(accessoryKey));
  const pinned = new Map<string, number>();
  for (const [p, name] of Object.entries(overrides)) {
    const i = (ACCESSORIES as readonly string[]).indexOf(name);
    if (i >= 0 && live.has(p)) pinned.set(p, i);
  }
  const reserved = new Set(pinned.values()); // auto picks stay off every accessory a live project chose
  const out = new Map([...prev].filter(([p, i]) => live.has(p) && !pinned.has(p) && !reserved.has(i)));
  for (const [p, i] of pinned) out.set(p, i);
  for (const key of live) {
    if (out.has(key)) continue;
    const taken = new Set([...out.values(), ...reserved]);
    let h = preferredAccessory(key);
    for (let i = 0; i < ACCESSORIES.length && taken.has(h); i++) h = (h + 1) % ACCESSORIES.length; // more projects than accessories: share the preferred one
    out.set(key, h);
  }
  return out;
}

function baseWidth(s: Slot, foldMinis: boolean) {
  const minis = folds(s, foldMinis) ? badgeWidth(s.miniCount) : minisWidth(s);
  return SLOT_PAD + 24 + (minis ? MINI_GAP + minis : 0);
}

/** Hover card height in px, measured from the rendered card (the window is sized from this; the card page is fixed-width). */
export function cardHeight(s: SessionView): number {
  const need = s.state === 'needs-permission';
  const rows = Math.min(s.subagents.length, 4) + (s.subagents.length > 4 ? 1 : 0);
  return 62 + (s.tool || (need && s.pending) ? 22 : 0) + (rows ? 5 + 22 * rows : 0) + (need ? 22 : 0);
}

/** List card height: rows only, capped so a long list scrolls instead of outgrowing the screen. */
export const LIST_ROWS = 8;
export const listHeight = (n: number) => 24 + 28 * Math.min(n, LIST_ROWS);

/** The strip publishes which sessions it folded into "+N" so the list card can show them. */
const HIDDEN_KEY = 'hiddenSessions';
export const publishHidden = (ids: string[]) => { try { localStorage.setItem(HIDDEN_KEY, JSON.stringify(ids)); } catch { /* storage unavailable: list stays empty */ } };
export const hiddenSessions = (): string[] => { try { return JSON.parse(localStorage.getItem(HIDDEN_KEY) ?? '[]'); } catch { return []; } };

/** The strip owns accessory assignment and publishes it so the card window shows the same icon. */
const ACC_KEY = 'projectAccessories';
export const publishAccessories = (m: Map<string, number>, on = true) => { try { localStorage.setItem(ACC_KEY, JSON.stringify([...m])); localStorage.setItem(ACC_KEY + 'On', String(on)); } catch { /* storage unavailable: card falls back to its own assignment */ } };
/** Whether the strip draws accessories (the card shows the icon only then); unknown = yes. */
export const accessoriesShown = () => { try { return localStorage.getItem(ACC_KEY + 'On') === 'true'; } catch { return false; } };
export function sharedAccessory(sessions: SessionView[], project: string): number {
  const session = sessions.find(s => s.project === project);
  const key = session ? accessoryKey(session) : project;
  try { const m = new Map<string, number>(JSON.parse(localStorage.getItem(ACC_KEY) ?? '[]')); if (m.has(key)) return m.get(key)!; } catch { /* fall through */ }
  return assignAccessories(sessions).get(key) ?? 0;
}

// Settings can close while the strip stays open. Keep temporary picks out of config.json.
export const SESSION_PICKS = 'sessionAccessories';
export function sessionPicks(sessions?: SessionView[]): Record<string, string> {
  try {
    const picks = JSON.parse(localStorage.getItem(SESSION_PICKS) ?? '{}');
    const keys = Object.keys(picks);
    if (sessions && keys.length) {
      const live = new Set(sessions.map(accessoryKey));
      for (const key of keys) if (!live.has(key)) delete picks[key];
      if (Object.keys(picks).length !== keys.length) localStorage.setItem(SESSION_PICKS, JSON.stringify(picks));
    }
    return picks;
  } catch { return {}; }
}

const needsYou = (s: SessionView) => s.state === 'needs-permission' || s.childNeedsYou;

// The renderer publishes every unslotted session to the list. In Usage mode only waiters belong there.
export function stripSnapshot(snap: Snapshot, show: Show = 'both') {
  const picks = sessionPicks(snap.sessions);
  return { ...snap, show, picks, sessions: show === 'usage' ? snap.sessions.filter(needsYou) : snap.sessions };
}

export function buildLayout(snap: Snapshot & { show?: Show; picks?: Record<string, string> }, prev: string[] = [], prevAcc?: Map<string, number>, overrides: Record<string, string> = {}, now = Date.now(), style: MeterStyle = 'a'): Layout {
  const { codex, reset } = meterWindows(snap, now);
  const notch = !!snap.dock?.notch; // menu bar icons sit right beside the notch: the reset time stays in the popover
  const meterW = (hideReset: boolean) => meterWidth(style, !!codex, !!reset && !hideReset);
  const hideMeter = snap.show === 'pips';
  if (snap.show === 'usage') {
    const count = snap.sessions.filter(needsYou).length;
    const more = count ? { count, needsYou: count } : null;
    const base = PAD + (more ? GAP + MORE : 0);
    const hideReset = notch || base + meterW(false) > snap.budgetPx;
    const noRoom = !!more && base + meterW(true) > snap.budgetPx;
    return { slots: [], more, showCodex: !!codex, foldMinis: false, hideTimer: false, hideReset,
      meterOnly: !more, hideMeter: noRoom, accs: new Map(),
      width: Math.min(snap.budgetPx, noRoom ? PAD + MORE : base + meterW(hideReset)) };
  }
  const sorted = order(snap.sessions, prev);
  const accs = assignAccessories(snap.sessions, prevAcc, { ...overrides, ...snap.picks });
  const toSlot = (s: SessionView): Slot => ({
    source: s.source, id: s.id, acc: accs.get(accessoryKey(s)) ?? 0, ctx: ctxStage(s.contextPct), bat: batStage(s.contextPct), hot: s.burnHot, state: s.state, chip: s.state === 'needs-permission',
    amber: needsYou(s),
    minis: s.subagents.slice(0, 4), miniCount: s.subagents.length,
    childDot: s.childNeedsYou && s.state !== 'needs-permission',
    sweat: snap.sweat && ['typing', 'searching', 'running', 'thinking'].includes(s.state),
    unseen: s.unseenDone && (s.state === 'done' || s.state === 'asleep'), waitingSinceMs: s.state === 'needs-permission' ? s.waitingSinceMs : null, reaction: s.reaction, width: 32,
  });
  const empty: Slot = { source: 'claude', id: '', acc: 0, ctx: 0, bat: 0, hot: false, state: 'asleep', chip: false, amber: false, minis: [], miniCount: 0, childDot: false, sweat: false, unseen: false, waitingSinceMs: null, reaction: null, width: 32 };
  const all = sorted.length ? sorted.map(toSlot) : [empty];
  const lastMeterStep = 2;
  const waiting = all.filter(s => s.amber).length;
  const urg = (s: Slot) => (s.amber ? -1 : RANK[s.state]);
  const priority = [...all].sort((a, b) => urg(a) - urg(b));
  let shown = Math.min(notch ? 1 : MAX_SLOTS, all.length); // notch: the most urgent session; hovering lists the rest
  for (let step = 0; ; step++) {
    const foldMinis = step >= 1, hideReset = notch || step >= 2;
    const showCodex = !!codex;
    if (step > lastMeterStep) shown--; // fold lowest urgency into +N
    // Urgency chooses the visible sessions, but they keep their stable order.
    const keep = priority.slice(0, shown);
    const vis = all.filter(s => keep.includes(s));
    const slots: Slot[] = vis.map(s => ({ ...s, width: baseWidth(s, foldMinis) }));
    const more = shown < all.length ? { count: all.length - shown, needsYou: Math.max(0, waiting - shown) } : null;
    const meterSpace = hideMeter ? 0 : meterW(hideReset) + GAP - PIP_INSET;
    const contentWidth = PAD + meterSpace + slots.reduce((w, s) => w + s.width, 0) + SLOT_GAP * (shown - 1);
    const width = contentWidth + (more ? SLOT_GAP + MORE : 0);
    const layout = { showCodex, slots, more, foldMinis, hideReset, hideTimer: hideReset, meterOnly: false, hideMeter, width, accs };
    if (width <= snap.budgetPx) return layout;
    if (step >= lastMeterStep && (shown <= waiting || hideMeter)) {
      // Drop the meter before folding a waiting session or losing its overflow button.
      if (width - meterSpace <= snap.budgetPx) return { ...layout, hideMeter: true, width: width - meterSpace };
      if (shown === 1) {
        const bare = PAD + 24 + SLOT_PAD + (more ? SLOT_GAP + MORE : 0);
        if (bare <= snap.budgetPx) {
          return { ...layout, hideMeter: true, slots: [{ ...slots[0], minis: [], miniCount: 0, width: 24 + SLOT_PAD }], width: bare };
        }
        return { ...layout, hideMeter: true, slots: [], more: { count: all.length, needsYou: waiting }, width: Math.min(PAD + MORE, snap.budgetPx) };
      }
    }
    if (step >= lastMeterStep && slots.length === 1) {
      // Keep the last Pip until even dropping the overflow chip won't make room.
      if (contentWidth <= snap.budgetPx) {
        return { ...layout, more: null, width: contentWidth };
      }
      const full = !notch && PAD + meterW(false) <= snap.budgetPx;
      return { ...layout, slots: [], more: null, hideReset: !full, meterOnly: true, width: full ? PAD + meterW(false) : Math.min(PAD + meterW(true), snap.budgetPx) };
    }
  }
}
export const STATS_CARD = { width: 248, height: 188 }; // matches #card.stats; the window is sized to the card so it sits right above the widget
