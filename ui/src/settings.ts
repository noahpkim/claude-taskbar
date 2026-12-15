// Settings page: every control applies immediately (no Save button).
import { invoke } from '@tauri-apps/api/core';
import { emit, listen } from '@tauri-apps/api/event';
import type { HooksStatus, Monitor, Placement, Settings, Snapshot } from './contract';
import { accessoryKey, SESSION_PICKS, sessionPicks } from './layout';
import { positionHtml } from './placement';
import { accessoriesHtml, applyAccessory, applyChange, hooksHtml, MAC, settingsHtml } from './settingsView';

const app = document.getElementById('app')!;
app.innerHTML = '<div id="hooks"></div><div id="form"></div><div id="pos"></div><div id="accs"></div><div id="msg" role="alert"></div>';
const form = document.getElementById('form')!, accsEl = document.getElementById('accs')!, posEl = document.getElementById('pos')!, hooksEl = document.getElementById('hooks')!, msg = document.getElementById('msg')!;
let current: Settings | null = null;
let monitors: Monitor[] = [];
let projects = new Map<string, string>(); // accessory key -> display label
let hooks: HooksStatus = { state: 'not-installed', text: '' };

function drawForm(s: Settings) {
  const focused = document.activeElement?.id;
  current = s;
  form.innerHTML = settingsHtml(s);
  posEl.innerHTML = MAC ? '' : positionHtml(s, monitors); // always at the notch
  drawAccs();
  if (focused) document.getElementById(focused)?.focus();
}
function drawAccs() { if (current) accsEl.innerHTML = accessoriesHtml(current, projects, sessionPicks()); }
const drawHooks = (busy = false) => { hooksEl.innerHTML = hooksHtml(hooks, busy); };
const same = (a: Settings, b: Settings) => JSON.stringify(a) === JSON.stringify(b);

async function save(next: Settings) {
  msg.textContent = '';
  const redraw = current?.accessoriesEnabled !== next.accessoriesEnabled || current.accessories !== next.accessories;
  current = next;
  if (redraw) drawAccs();
  try {
    const stored = await invoke<Settings>('set_settings', { settings: next });
    if (!same(stored, next)) drawForm(stored); // e.g. the threshold was clamped
    else current = stored;
  } catch (e) {
    msg.textContent = `Couldn't save: ${String(e)}`;
    drawForm(await invoke<Settings>('get_settings')); // show what is really stored
  }
}

form.addEventListener('input', e => {
  const t = e.target as HTMLInputElement;
  if (t.id === 'usageWarnPct') { // label follows the thumb; commit on release (change)
    document.getElementById('warnVal')!.textContent = `${t.value}%`;
    t.style.setProperty('--fill', `${((+t.value - 50) / 45) * 100}%`);
  }
});
form.addEventListener('change', e => {
  const t = e.target as HTMLInputElement;
  if (!current || !t.id) return;
  void save(applyChange(current, (t.type === 'radio' ? t.name : t.id) as keyof Settings, t.type === 'checkbox' ? t.checked : t.type === 'radio' ? t.value : +t.value));
});

posEl.addEventListener('change', e => {
  if (!current) return;
  const t = e.target as HTMLInputElement | HTMLSelectElement;
  const patch = t.id === 'monitor' ? { monitor: t.value || null } : { placement: t.value as Placement };
  void save({ ...current, ...patch });
});

accsEl.addEventListener('click', async e => {
  const b = (e.target as HTMLElement).closest<HTMLButtonElement>('button[data-project]');
  if (!b || !current) return;
  const key = b.dataset.project!, name = b.dataset.acc || null;
  if (!key.startsWith('/')) return save(applyAccessory(current, key, name));
  msg.textContent = '';
  try {
    const picks = sessionPicks();
    if (name) picks[key] = name;
    else delete picks[key];
    localStorage.setItem(SESSION_PICKS, JSON.stringify(picks));
    drawAccs();
    await emit('settings', current); // refresh the strip without saving session keys
  } catch (err) { msg.textContent = `Couldn't apply accessory: ${String(err)}`; }
});

hooksEl.addEventListener('click', async e => {
  const id = (e.target as HTMLElement).closest('button')?.id;
  if (id !== 'install' && id !== 'uninstall') return;
  drawHooks(true);
  try { hooks = await invoke<HooksStatus>(id === 'install' ? 'install_hooks' : 'uninstall_hooks'); }
  catch (err) { hooks = { state: 'failed', text: String(err) }; }
  drawHooks();
});

async function start() {
  if (import.meta.env.DEV && location.search.includes('mock')) await (await import('./mock')).installMock();
  await listen<Settings>('settings', e => { if (!current || !same(current, e.payload)) drawForm(e.payload); });
  const onSnap = (s: Snapshot | null) => {
    if (!s) return;
    document.documentElement.dataset.theme = s.theme;
    const p = new Map(s.sessions.filter(x => x.source === 'claude').map(x => [accessoryKey(x), x.project]));
    if (p.size !== projects.size || [...p].some(([k, label]) => projects.get(k) !== label)) { projects = p; drawAccs(); }
  };
  await listen<Snapshot>('snapshot', e => onSnap(e.payload));
  onSnap(await invoke<Snapshot | null>('get_snapshot'));
  try { monitors = await invoke<Monitor[]>('list_monitors'); } catch { /* older backend: no monitor choice */ }
  drawForm(await invoke<Settings>('get_settings'));
  hooks = await invoke<HooksStatus>('hooks_status');
  drawHooks();
}
void start();
