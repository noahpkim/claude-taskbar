// Pure pieces of the Settings page: form HTML from state, and applying one control change.
import type { HooksStatus, MeterStyle, Settings, Show } from './contract';
import { ACCESSORIES } from './layout';

const SHOW: [Show, string][] = [['both', 'Both'], ['pips', 'Pips'], ['usage', 'Usage']];
const STYLES: [MeterStyle, string][] = [['a', 'Readout'], ['c', 'Rings'], ['d', 'Pill'], ['b', 'Blocks']];
export const WARN_MIN = 50, WARN_MAX = 95;
type BoolKey = { [K in keyof Settings]-?: Settings[K] extends boolean ? K : never }[keyof Settings];

/** The new Settings after control `id` changed to `value`; the threshold is clamped like the backend does. */
export function applyChange(s: Settings, id: keyof Settings, value: boolean | number | string): Settings {
  if (id === 'usageWarnPct') return { ...s, usageWarnPct: Math.min(WARN_MAX, Math.max(WARN_MIN, Math.round(Number(value)))) };
  if (id === 'show' || id === 'meterStyle') {
    const options = id === 'show' ? SHOW : STYLES;
    return options.some(([v]) => v === value) ? { ...s, [id]: value } : s;
  }
  return { ...s, [id]: Boolean(value) };
}

const sw = (id: BoolKey, label: string, s: Settings) =>
  `<input type="checkbox" role="switch" class="sw" id="${id}" aria-label="${label}"${s[id] ? ' checked' : ''}>`;

const segments = (id: 'show' | 'meterStyle', label: string, options: [string, string][], selected: string) =>
  `<div class="r tall" id="${id}Row"><span class="grow" id="${id}Label">${label}</span><span class="segs" role="radiogroup" aria-labelledby="${id}Label">${options.map(([v, l]) =>
    `<label class="seg"><input type="radio" name="${id}" value="${v}" id="${id}-${v}"${selected === v ? ' checked' : ''}>${l}</label>`).join('')}</span></div>`;

export function settingsHtml(s: Settings): string {
  const tapLabel = "Read exact usage from Claude Code's status line";
  const startLabel = MAC ? 'Open at login' : 'Start with Windows';
  const pct = ((s.usageWarnPct - WARN_MIN) / (WARN_MAX - WARN_MIN)) * 100;
  return `<section><h2>Notifications</h2><div class="card">
    <div class="cols" aria-hidden="true"><span class="grow"></span><span>Sound</span><span>Toast</span></div>
    <div class="r"><label class="grow" for="soundsPermission">Needs permission</label><span class="c">${sw('soundsPermission', 'Sound for needs permission', s)}</span><span class="c">${sw('toastPermission', 'Toast for needs permission', s)}</span></div>
    <div class="r"><label class="grow" for="soundsDone">Task finished</label><span class="c">${sw('soundsDone', 'Sound for task finished', s)}</span><span class="c">${sw('toastDone', 'Toast for task finished', s)}</span></div>
    <div class="r"><label class="grow" for="toastUsage">Usage warning</label><span class="c"></span><span class="c">${sw('toastUsage', 'Toast for usage warning', s)}</span></div>
    <div class="r tall"><label class="grow" for="usageWarnPct">Warn at</label>
      <input type="range" id="usageWarnPct" min="${WARN_MIN}" max="${WARN_MAX}" step="1" value="${s.usageWarnPct}" style="--fill:${pct}%">
      <output id="warnVal" for="usageWarnPct">${s.usageWarnPct}%</output></div>
  </div></section>
  <section><h2>Usage</h2><div class="card">
    <div class="r tall"><label class="grow" for="statuslineTap">${tapLabel}</label>${sw('statuslineTap', tapLabel, s)}</div>
  </div><p class="foot">Wraps your existing status line; it keeps working.</p></section>
  <section><h2>Appearance</h2><div class="card">
    <style>#showRow:has(#show-pips:checked) + #meterStyleRow { display: none; }</style>
    <div class="r"><label class="grow" for="accessoriesEnabled">Accessories</label>${sw('accessoriesEnabled', 'Accessories', s)}</div>
    ${segments('show', 'Show', SHOW, s.show ?? 'both')}
    ${MAC ? '' : segments('meterStyle', 'Meter style', STYLES, s.meterStyle)}
  </div></section>
  <section><h2>Startup</h2><div class="card"><div class="r"><label class="grow" for="startWithWindows">${startLabel}</label>${sw('startWithWindows', startLabel, s)}</div></div></section>`;
}

const STATUS_CLASS: Record<HooksStatus['state'], string> = { installed: 'ok', outdated: 'warn', 'not-installed': 'none', failed: 'warn' };
const STATUS_TEXT: Record<HooksStatus['state'], string> = { installed: 'Installed', outdated: 'Needs repair', 'not-installed': 'Not installed', failed: 'Setup failed' };

export function hooksHtml(h: HooksStatus, busy = false): string {
  const dis = busy ? ' disabled' : '';
  const buttons = h.state === 'installed' ? `<button id="uninstall"${dis}>Uninstall</button>`
    : h.state === 'outdated' ? `<button id="install" class="pri"${dis}>Repair</button><button id="uninstall"${dis}>Uninstall</button>`
    : `<button id="install" class="pri"${dis}>Install</button>`;
  const detail = h.state === 'failed' && h.text ? `<div class="err" role="alert">${h.text.replace(/[&<>]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;' })[c]!)}</div>` : '';
  const explain = h.state === 'not-installed';
  return `<section><h2>Hooks (Claude Code and Codex)</h2>
    ${explain ? '<p class="foot">Lets the widget see your Claude Code and Codex sessions. Adds entries to ~/.claude/settings.json and ~/.codex/hooks.json; a backup is kept.</p>' : ''}
    <div class="card"><div class="r tall"><span class="stat ${STATUS_CLASS[h.state]}"><i></i>${STATUS_TEXT[h.state]}</span><span class="grow"></span>${buttons}</div>${detail}</div>
    ${explain ? '' : '<p class="foot">Your settings file is backed up before any change.</p>'}</section>`;
}

/** Running on macOS, where the strip sits at the notch. */
export const MAC = /Macintosh/.test(globalThis.navigator?.userAgent ?? '');

const escA = (s: string) => s.replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]!);

/** The new Settings after choosing `name` for a project; null = back to Auto. */
export function applyAccessory(s: Settings, project: string, name: string | null): Settings {
  const { [project]: _gone, ...rest } = s.accessories ?? {};
  return { ...s, accessories: name ? { ...rest, [project]: name } : rest };
}

/** One row per live Claude project or unplaced session. */
export function accessoriesHtml(s: Settings, liveProjects: Map<string, string>, picks: Record<string, string> = {}): string {
  if (!s.accessoriesEnabled || !liveProjects.size) return '';
  const chosen = { ...s.accessories, ...picks };
  const row = ([p, label]: [string, string]) => `<div class="r acc" role="group" aria-label="Accessory for ${escA(label)}"><span class="pn" title="${escA(label)}">${escA(label)}</span><span class="grow"></span><span class="abs">`
    + ACCESSORIES.map(a => `<button class="ab${chosen[p] === a ? ' on' : ''}" data-project="${escA(p)}" data-acc="${a}" aria-label="${a}" aria-pressed="${chosen[p] === a}" title="${a}"><i style="background-image:url(sprites/acc/icon-${a}.png)"></i></button>`).join('') + '</span>'
    + `<button class="ab auto${chosen[p] ? '' : ' on'}" data-project="${escA(p)}" data-acc="" aria-pressed="${!chosen[p]}">Auto</button></div>`;
  return `<section><h2>Pip accessories</h2><div class="card">${[...liveProjects].map(row).join('')}</div></section>`;
}
