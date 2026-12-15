import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { CardKind, CardRequest, FocusResult, Settings, Snapshot } from './contract';
import { cardHeight, listHeight, STATS_CARD, stripSnapshot } from './layout';
import { render } from './render';
import { dockLayout } from './placement';
import { getCurrentWindow } from '@tauri-apps/api/window';

const root = document.getElementById('strip')!;
// Shown until the first snapshot arrives (get_snapshot returns null before then).
const EMPTY: Snapshot = {
  dock: { edge: 'bottom', side: 'left' },
  v: 1, seq: 0, sessions: [], codexUsage: null, sweat: false, sounds: true, theme: 'dark', visible: true, budgetPx: 440, dpr: 1,
  usage: { status: 'unavailable', reason: null, fiveHour: null, sevenDay: null, fetchedAtMs: null, nextPollAtMs: null, fiveHourFullAtMs: null, ageMs: null },
};
let snap: Snapshot = EMPTY;
let lastWidth = -1;
let accOverrides: Record<string, string> = {}; // Settings.accessories
let accOn = false, meterStyle = 'a'; // Settings.accessoriesEnabled / meterStyle
let show: Settings['show'];
let warnPct = 80; // usageWarnPct setting; drives the red/sweat steps
function apply(s: Snapshot | null) {
  snap = s ?? EMPTY;
  const { direction, floating } = dockLayout(snap.dock);
  root.style.flexDirection = direction;
  root.classList.toggle('float', floating);
  const w = Math.ceil(render(stripSnapshot(snap, show), root, Date.now(), warnPct, accOverrides, accOn, meterStyle));
  const notch = snap.dock.notch;
  root.classList.toggle('notch', !!notch);
  if (notch) return wrapNotch(notch);
  if (w !== lastWidth) { lastWidth = w; void invoke('set_strip_width', { width: w }); }
}

/** macOS: Pips left of the notch, meter right of it; the window is placed so the gap lands on the notch. */
let lastLeft = -1;
function wrapNotch([notchW, notchH]: [number, number]) {
  root.style.setProperty('--nw', `${notchW}px`);
  root.style.setProperty('--nh', `${notchH}px`);
  const left = document.getElementById('agents')!.offsetWidth;
  const width = left + notchW + document.getElementById('meter')!.offsetWidth;
  root.style.width = `${width}px`;
  if (width !== lastWidth || left !== lastLeft) { lastWidth = width; lastLeft = left; void invoke('set_strip_width', { width, left }); }
}

/** Cards line up with the control that opened them, or centre under the notch. */
const anchor = (el: HTMLElement, width: number) => Math.round(snap.dock.notch ? (root.offsetWidth - width) / 2 : el.getBoundingClientRect().left);

const slotOf = (e: Event) => (e.target as HTMLElement).closest<HTMLElement>('.ag');

// meter click toggles the stats popover (also closes on click-outside / Esc, reported by `card_hidden`)
let open: CardKind | null = null; // the click-opened popover (stats or hidden-session list), if any
root.addEventListener('click', e => {
  const t = e.target as HTMLElement, more = t.closest<HTMLElement>('.more'), el = more ?? t.closest<HTMLElement>('.use');
  if (!el) return;
  const kind: CardKind = more ? 'list' : 'stats';
  if (open === kind) { open = null; void invoke('hide_card'); return; }
  open = kind;
  const size = more ? { width: 248, height: listHeight(+(more.dataset.n ?? 0)) } : STATS_CARD;
  const req: CardRequest = { kind, anchorX: anchor(el, size.width), ...size };
  void invoke('show_card', { req });
});

// click -> focus; pointerdown only. In the floating panel, a press with no Pip or meter under it drags the window.
root.addEventListener('pointerdown', async e => {
  if (e.button !== 0) return;
  const id = slotOf(e)?.dataset.id;
  if (!id) {
    if (root.classList.contains('float') && !(e.target as HTMLElement).closest('.ag, .use, .more')) {
      await getCurrentWindow().startDragging().catch(err => console.warn('Drag failed:', err));
    }
    return;
  }
  const r = await invoke<FocusResult>('focus_session', { sessionId: id });
  if (!r.ok) console.warn('focus_session failed:', r.reason);
});

document.addEventListener('contextmenu', e => {
  e.preventDefault();
  const sessionId = slotOf(e)?.dataset.id;
  if (!sessionId) { void invoke('open_settings'); return; }
  clearTimeout(showT);
  void invoke('show_session_menu', { sessionId }).catch(err => console.warn('Session menu failed:', err));
});

// hover card: open after 200 ms on a slot, close 100 ms after the pointer leaves
let showT: number | undefined, hideT: number | undefined;
function enter(el: HTMLElement) {
  const id = el.dataset.id;
  if (!id) return;
  clearTimeout(hideT); clearTimeout(showT);
  showT = window.setTimeout(() => {
    const s = snap.sessions.find(x => x.id === id);
    if (!s) return;
    const n = snap.sessions.length, list = !!snap.dock.notch && n > 1; // the notch shows one Pip, so hovering lists them all
    const req: CardRequest = { kind: list ? 'list' : 'agent', sessionId: id, anchorX: anchor(el, 248), width: 248, height: list ? listHeight(n) : cardHeight(s) };
    open = null;
    void invoke('show_card', { req });
  }, 200);
}
function leave() {
  clearTimeout(showT); clearTimeout(hideT);
  hideT = window.setTimeout(() => { if (!open) void invoke('hide_card'); }, 100); // an open popover stays
}
root.addEventListener('pointerover', e => { const el = slotOf(e); if (el && !snap.dock.notch && !el.contains(e.relatedTarget as Node)) enter(el); });
root.addEventListener('pointerout', e => { const el = slotOf(e); if (el && !snap.dock.notch && !el.contains(e.relatedTarget as Node)) leave(); });

// macOS: the strip is never the key window, so WebKit sends it no hover events; the backend reports the pointer instead
let hoverId: string | undefined;
function pointerAt(at: [number, number] | null) {
  const t = at && document.elementFromPoint(...at), el = t?.closest<HTMLElement>('.ag') ?? null;
  root.querySelectorAll('.hov').forEach(x => x.classList.remove('hov'));
  t?.closest('.ag, .use, .more')?.classList.add('hov');
  if (el?.dataset.id === hoverId) return;
  hoverId = el?.dataset.id;
  if (el) enter(el); else leave();
}

async function start() {
  if (import.meta.env.DEV && location.search.includes('mock')) await (await import('./mock')).installMock();
  await listen<Snapshot>('snapshot', e => apply(e.payload));
  await listen<[number, number] | null>('pointer', e => pointerAt(e.payload));
  await listen('card_hidden', () => { open = null; });
  const take = (s: Settings) => { warnPct = s.usageWarnPct; accOverrides = s.accessories ?? {}; accOn = s.accessoriesEnabled; meterStyle = s.meterStyle; show = s.show; };
  const setWarn = (s: Settings) => { take(s); apply(snap); };
  await listen<Settings>('settings', e => setWarn(e.payload));
  try { take(await invoke<Settings>('get_settings')); } catch { /* older backend: keep the default */ }
  apply(await invoke<Snapshot | null>('get_snapshot'));
  setInterval(() => apply(snap), 60_000); // reset countdown; keyed patching only touches the meter
}
void start();
