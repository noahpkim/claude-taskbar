// Card page: the hover card for a session, or the stats popover, depending on the last `card` request.
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { CardRequest, FocusResult, Snapshot, Stats } from './contract';
import { cardHtml, listHtml } from './cardView';
import { hiddenSessions } from './layout';
import { recentCodex } from './usage';
import { statsHtml } from './statsView';

const root = document.getElementById('card')!;
let snap: Snapshot | null = null, req: CardRequest | null = null, stats: Stats | null = null;
let statsAt = 0;
let awaitingReady = false; // a new request whose first render has not been announced yet

/** Stats are cached by the backend; refetch at most every 30 s. */
function refreshStats() {
  if (Date.now() - statsAt < 30_000) return;
  statsAt = Date.now();
  void invoke<Stats>('get_stats').then(s => { stats = s; draw(); });
}

/** Fade in, then tell the window it can be shown: content is in the DOM and has had two frames to paint. */
function announce() {
  awaitingReady = false;
  root.classList.remove('in');
  void root.offsetWidth; // restart the fade
  root.classList.add('in');
  requestAnimationFrame(() => requestAnimationFrame(() => void invoke('card_ready')));
}

function draw() {
  if (snap) {
    document.documentElement.dataset.theme = snap.theme;
    document.documentElement.classList.toggle('paused', !snap.visible);
  }
  root.classList.toggle('stats', req?.kind === 'stats');
  root.classList.toggle('list', req?.kind === 'list');
  let html = '';
  if (req?.kind === 'stats') {
    refreshStats();
    if (stats) html = statsHtml(stats, snap?.usage, recentCodex(snap, Date.now())); // stale numbers beat an empty card; refreshed when they arrive
  } else if (req?.kind === 'list') {
    const ids = new Set(hiddenSessions());
    html = listHtml(snap?.sessions.filter(s => ids.has(s.id)) ?? [], window.devicePixelRatio || 1);
  } else {
    const s = req?.kind === 'agent' && snap?.sessions.find(x => x.id === req!.sessionId);
    if (s) {
      refreshStats();
      html = cardHtml(s, Date.now(), window.devicePixelRatio || 1, stats?.computing ? undefined : stats?.bySession[s.id], snap!.sessions);
    }
  }
  if (!html) { root.hidden = true; root.innerHTML = ''; return; }
  root.innerHTML = html;
  root.hidden = false;
  if (awaitingReady) announce();
}

async function start() {
  if (import.meta.env.DEV && location.search.includes('mock')) await (await import('./mock')).installMock();
  await listen<Snapshot>('snapshot', e => { snap = e.payload; draw(); });
  await listen<CardRequest>('card', e => {
    const kindChanged = req?.kind !== e.payload.kind;
    req = e.payload; awaitingReady = true; statsAt = 0;
    if (kindChanged) { root.hidden = true; root.innerHTML = ''; } // nothing stale from the other kind
    draw();
  });
  root.addEventListener('click', async e => {
    const li = (e.target as HTMLElement).closest<HTMLElement>('.li');
    if (!li?.dataset.id) return;
    const r = await invoke<FocusResult>('focus_session', { sessionId: li.dataset.id });
    if (r.ok) void invoke('hide_card');
    else li.querySelector('.st')!.textContent = "Couldn't find this terminal";
  });
  addEventListener('keydown', e => { if (e.key === 'Escape') void invoke('hide_card'); });
  snap = await invoke<Snapshot | null>('get_snapshot');
  req = await invoke<CardRequest | null>('get_card');
  awaitingReady = req != null;
  draw();
  setInterval(() => { if (req?.kind === 'agent') draw(); }, 1000); // elapsed times
}
void start();
