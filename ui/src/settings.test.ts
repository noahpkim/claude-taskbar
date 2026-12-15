import { describe, expect, it, vi } from 'vitest';
import fixture from '../../src-tauri/tests/fixtures/snapshot.example.json';
import type { Snapshot } from './contract';
import { flameIcon } from './cardView';
import { ctxStage, heatStep } from './heat';
import { ACCESSORIES, assignAccessories, buildLayout, publishAccessories, sessionPicks, sharedAccessory, stripSnapshot } from './layout';
import { dockLayout, positionHtml } from './placement';
import { activeReaction, waitLabel } from './reactions';
import { accessoriesHtml, applyAccessory, applyChange, hooksHtml, settingsHtml } from './settingsView';

const snap = fixture as unknown as Snapshot;
const defaults = { placement: 'auto' as const, monitor: null, soundsPermission: true, soundsDone: true, toastPermission: true, toastDone: false, toastUsage: true, usageWarnPct: 80, statuslineTap: false, startWithWindows: false, accessoriesEnabled: false, meterStyle: 'a' as const, accessories: {} };

describe('settings form', () => {
  it('shows the status line switch off by default and reflects both changes', () => {
    const html = settingsHtml(defaults);
    expect(html.match(/type="checkbox"[^>]*id="statuslineTap"/g)).toHaveLength(1);
    expect(html).toContain(`for="statuslineTap">Read exact usage from Claude Code's status line</label>`);
    expect(html).toContain('Wraps your existing status line; it keeps working.');
    expect(html).not.toMatch(/id="statuslineTap"[^>]*checked/);
    const on = applyChange(defaults, 'statuslineTap', true);
    expect(settingsHtml(on)).toMatch(/id="statuslineTap"[^>]*checked/);
    expect(applyChange(on, 'statuslineTap', false)).toEqual(defaults);
  });
  it('shows and hides live project pickers immediately, before save resolves', async () => {
    const form = { innerHTML: '', addEventListener: vi.fn() };
    const accs = { innerHTML: '', addEventListener: vi.fn() };
    const home = ['a', 'b'].map((id, i) => ({ ...snap.sessions[0], id, startedAtMs: 1, project: `#${i + 1} / noahp` }));
    const stored = new Map<string, string>();
    vi.stubGlobal('localStorage', { getItem: (k: string) => stored.get(k), setItem: (k: string, v: string) => stored.set(k, v) });
    vi.stubGlobal('location', { search: '' });
    vi.stubGlobal('document', { documentElement: { dataset: {} },
      getElementById: (id: string) => id === 'form' ? form : id === 'accs' ? accs : { addEventListener: vi.fn() } });
    const emit = vi.fn();
    vi.doMock('@tauri-apps/api/event', () => ({ listen: vi.fn(), emit }));
    vi.doMock('@tauri-apps/api/core', () => ({ invoke: (cmd: string) => {
      if (cmd === 'get_snapshot') return { sessions: [
        ...home,
        { project: 'api', source: 'claude' },
        { project: 'api', source: 'claude' },
        { project: 'api', source: 'codex' },
        { project: 'robot', source: 'codex' },
      ] };
      if (cmd === 'get_settings') return { ...defaults, accessories: { robot: 'crown' } };
      if (cmd === 'set_settings') return new Promise(() => {});
      return [];
    } }));
    try {
      await import('./settings');
      await vi.waitFor(() => expect(form.innerHTML).toContain('accessoriesEnabled'));
      const change = form.addEventListener.mock.calls.find(([name]) => name === 'change')![1];
      const toggle = (checked: boolean) => change({ target: { id: 'accessoriesEnabled', type: 'checkbox', checked } });
      toggle(true);
      expect(accs.innerHTML.match(/aria-label="Accessory for api"/g)).toHaveLength(1);
      expect(accs.innerHTML).not.toContain('data-project="robot"');
      expect(accs.innerHTML.match(/aria-label="Accessory for #\d \/ noahp"/g)).toHaveLength(2);
      expect(accs.innerHTML).toContain('data-project="/1/a"');
      expect(accs.innerHTML).toContain('data-project="/1/b"');
      const click = accs.addEventListener.mock.calls.find(([name]) => name === 'click')![1];
      const pick = (project: string, acc: string) => click({ target: { closest: () => ({ dataset: { project, acc } }) } });
      await pick('/1/a', 'cap');
      await pick('/1/b', 'crown');
      expect(emit).toHaveBeenLastCalledWith('settings', expect.objectContaining({ accessories: { robot: 'crown' } }));
      const layout = buildLayout(stripSnapshot({ ...snap, sessions: home }));
      expect(layout.slots.map(s => ACCESSORIES[s.acc])).toEqual(['cap', 'crown']);
      publishAccessories(layout.accs);
      expect(ACCESSORIES[sharedAccessory(home, '#2 / noahp')]).toBe('crown');
      stripSnapshot({ ...snap, sessions: home }, 'usage');
      expect(sessionPicks()).toEqual({ '/1/a': 'cap', '/1/b': 'crown' });
      await pick('/1/b', '');
      expect(sessionPicks()).toEqual({ '/1/a': 'cap' });
      stripSnapshot({ ...snap, sessions: [] });
      expect(sessionPicks()).toEqual({});
      toggle(false);
      expect(accs.innerHTML).toBe('');
    } finally {
      vi.unstubAllGlobals();
      vi.doUnmock('@tauri-apps/api/core');
      vi.doUnmock('@tauri-apps/api/event');
    }
  });
  it('renders one labelled control per setting with the stored values', () => {
    const h = settingsHtml(defaults);
    for (const id of ['soundsPermission', 'soundsDone', 'toastPermission', 'toastDone', 'toastUsage', 'startWithWindows', 'usageWarnPct']) expect(h).toContain(`id="${id}"`);
    expect(h).not.toMatch(/id="toastDone"[^>]*checked/); // toastDone is off
    expect(h).toMatch(/id="toastPermission"[^>]*checked/);
    expect(h).toContain('value="80"');
    expect(h).toContain('80%');
    expect(h.toLowerCase()).not.toContain('hotkey');
  });
  it('a change replaces exactly one field; the threshold is clamped to 50..95', () => {
    expect(applyChange(defaults, 'toastDone', true)).toEqual({ ...defaults, toastDone: true });
    expect(applyChange(defaults, 'usageWarnPct', 99).usageWarnPct).toBe(95);
    expect(applyChange(defaults, 'usageWarnPct', 10).usageWarnPct).toBe(50);
    expect(applyChange(defaults, 'usageWarnPct', 87.4).usageWarnPct).toBe(87);
  });
  it('explains missing hooks above the primary Install button', () => {
    const help = 'Lets the widget see your Claude Code and Codex sessions. Adds entries to ~/.claude/settings.json and ~/.codex/hooks.json; a backup is kept.';
    const html = hooksHtml({ state: 'not-installed', text: '' });
    expect(html).toContain(help);
    expect(html.indexOf(help)).toBeLessThan(html.indexOf('<button id="install" class="pri">Install</button>'));
    for (const state of ['installed', 'outdated', 'failed'] as const) {
      expect(hooksHtml({ state, text: '' })).not.toContain(help);
    }
  });
  it('hook buttons follow the status', () => {
    expect(hooksHtml({ state: 'installed', text: '' })).toMatch(/id="uninstall"/);
    expect(hooksHtml({ state: 'installed', text: '' })).not.toMatch(/id="install"/);
    expect(hooksHtml({ state: 'outdated', text: '' })).toContain('Repair');
    const bad = hooksHtml({ state: 'failed', text: '<oops>' });
    expect(bad).toContain('&lt;oops&gt;');
    expect(bad).toContain('role="alert"');
    expect(hooksHtml({ state: 'installed', text: '' }, true)).toContain('disabled');
  });
});

describe('usage heat and context backpack', () => {
  const usage = (five: number, seven: number | null) => ({
    ...snap.usage, fiveHour: { pct: five, precise: five, resetsAtMs: null }, sevenDay: seven == null ? null : { pct: seven, precise: seven, resetsAtMs: null },
  });
  it('heat steps at the warn setting, 90 and 97, from the higher of the two windows', () => {
    expect([79, 80, 89, 90, 96, 97].map(p => heatStep(usage(p, null), 80))).toEqual([0, 1, 1, 2, 2, 3]);
    expect(heatStep(usage(10, 91), 80)).toBe(2);
    expect(heatStep(usage(85, null), 70)).toBe(1);
    expect(heatStep(usage(92, null), 95)).toBe(0);
  });
  it('backpack stages: none below 40, then 40-69, 70-89, 90+', () => {
    expect([null, 0, 39, 40, 69, 70, 89, 90, 100].map(ctxStage)).toEqual([0, 0, 0, 1, 1, 2, 2, 3, 3]);
  });
  it('slots carry the stage and the flame; the card shows the share row only when known', () => {
    const s = { ...snap.sessions[0], contextPct: 75, burnHot: true, burnShare: 0.62 };
    const l = buildLayout({ ...snap, sessions: [s] });
    expect(l.slots[0]).toMatchObject({ ctx: 2, hot: true });
    expect(flameIcon(s, 2)).toContain('class="fi"');
    expect(flameIcon({ ...s, burnHot: false }, 2)).toBe('');
  });
});

describe('accessory override', () => {
  const at = (project: string, i: number) => ({ ...snap.sessions[0], id: project, project, startedAtMs: i });
  const ss = ['a', 'b', 'c'].map(at);
  it('wins over auto-assignment; auto picks avoid every overridden accessory', () => {
    const auto = assignAccessories(ss);
    const taken = auto.get('b')!; // override a to what b would get
    const out = assignAccessories(ss, auto, { a: ACCESSORIES[taken] });
    expect(out.get('a')).toBe(taken);
    expect(out.get('b')).not.toBe(taken);
    expect(new Set(out.values()).size).toBe(3);
  });
  it('ignores unknown names and projects that are not live', () => {
    expect(assignAccessories(ss, undefined, { a: 'tophat', ghost: 'crown' })).toEqual(assignAccessories(ss));
  });
  it('picker applies saved choices to live projects and Auto clears the override', () => {
    const s = applyAccessory({ ...defaults, accessoriesEnabled: true }, 'api', 'crown');
    const projects = new Map([['api', 'api']]);
    const h = accessoriesHtml(s, projects);
    expect(h).toContain('data-project="api"');
    expect(h).toMatch(/data-acc="crown"[^>]*aria-pressed="true"/);
    expect(applyAccessory(s, 'api', null).accessories).toEqual({});
    expect(accessoriesHtml(s, new Map())).toBe('');
    expect(accessoriesHtml({ ...s, accessoriesEnabled: false }, projects)).toBe(''); // gate: hidden when off
  });
});

describe('reactions and the wait timer', () => {
  const r = { kind: 'push' as const, atMs: 100_000 };
  it('plays once for its own 2.5 s and never again', () => {
    const seen = new Map<string, number>();
    expect(activeReaction(seen, 's', r, 101_000)).toBe('push');
    expect(activeReaction(seen, 's', r, 101_500)).toBe('push'); // re-render inside the window
    expect(activeReaction(seen, 's', r, 103_000)).toBeNull();
    expect(activeReaction(seen, 's', { ...r, atMs: 110_000 }, 110_100)).toBe('push'); // a new atMs plays
  });
  it('ignores a reaction older than 10 s at first sight (restart), but not at the 10 s edge', () => {
    expect(activeReaction(new Map(), 's', r, 100_000 + 10_001)).toBeNull();
    expect(activeReaction(new Map(), 's', r, 101_000)).toBe('push');
    expect(activeReaction(new Map(), 's', null, 101_000)).toBeNull();
  });
  it('a reaction seen while amber is spent', () => {
    const seen = new Map<string, number>();
    activeReaction(seen, 's', r, 100_500); // drawn nowhere (amber), but recorded
    expect(seen.get('s')).toBe(100_000);
    expect(activeReaction(seen, 's', r, 103_000)).toBeNull();
  });
  it('timer format: hidden under a minute, 1m..59m, then 1h+', () => {
    const f = (min: number, sec = 0) => waitLabel(0, min * 60_000 + sec * 1000);
    expect([f(0, 59), f(1), f(4, 30), f(59, 59), f(60), f(300)]).toEqual(['', '1m', '4m', '59m', '1h+', '1h+']);
    expect(waitLabel(null, 5e6)).toBe('');
  });
  it('the layout carries sign, timer and reaction only where they apply', () => {
    const s = (state: string, extra: object) => ({ ...snap.sessions[0], id: state, project: state, state, ...extra }) as unknown as typeof snap.sessions[0];
    const l = buildLayout({ ...snap, sessions: [s('done', { unseenDone: true }), s('typing', { unseenDone: true }), s('needs-permission', { waitingSinceMs: 5 }), s('typing', { id: 'w', waitingSinceMs: 5 })] });
    expect(l.slots.map(x => x.unseen)).toEqual([true, false, false, false]);
    expect(l.slots.map(x => x.waitingSinceMs)).toEqual([null, null, 5, null]);
  });
});

describe('widget position', () => {
  it('right side mirrors, float is a panel, left and unknown are plain', () => {
    expect(dockLayout({ edge: 'bottom', side: 'right' })).toEqual({ direction: 'row-reverse', floating: false });
    expect(dockLayout({ edge: 'bottom', side: 'float' })).toEqual({ direction: 'row', floating: true });
    expect(dockLayout({ edge: 'top', side: 'left' })).toEqual({ direction: 'row', floating: false });
    expect(dockLayout().direction).toBe('row');
  });
  it('monitor select only with more than one display; the chosen side is checked', () => {
    const one = [{ id: 'a', label: 'A', primary: true }], two = [...one, { id: 'b', label: 'B', primary: false }];
    expect(positionHtml(defaults, one)).not.toContain('id="monitor"');
    const h = positionHtml({ ...defaults, placement: 'right', monitor: 'b' }, two);
    expect(h).toContain('id="monitor"');
    expect(h).toMatch(/name="placement"[^>]*value="right" checked/);
    expect(h).toMatch(/value="b" selected/);
  });
});

describe('appearance', () => {
  it('defaults Show to Both and hides Meter style live while Pips is checked', () => {
    const html = settingsHtml(defaults);
    expect(html).toMatch(/Appearance[^]*>Show<[^]*id="show-both" checked>Both<[^]*>Pips<[^]*>Usage<[^]*>Meter style</);
    expect(html).toContain('#showRow:has(#show-pips:checked) + #meterStyleRow { display: none; }');
    for (const show of ['pips', 'usage', 'both']) {
      const next = applyChange(defaults, 'show', show);
      expect(next).toEqual({ ...defaults, show });
      expect(settingsHtml(next)).toContain(`name="show" value="${show}" id="show-${show}" checked`);
    }
    expect(applyChange(defaults, 'show', 'none')).toBe(defaults);
  });
  it('toggle round-trips through applyChange', () => {
    expect(applyChange(defaults, 'accessoriesEnabled', true).accessoriesEnabled).toBe(true);
    expect(settingsHtml(defaults)).toMatch(/id="accessoriesEnabled"(?![^>]*checked)/);
  });
  it('meter style round-trips; unknown values are ignored', () => {
    for (const v of ['a', 'c', 'd'] as const) expect(applyChange(defaults, 'meterStyle', v).meterStyle).toBe(v);
    expect(applyChange(defaults, 'meterStyle', 'z').meterStyle).toBe('a');
    expect(settingsHtml({ ...defaults, meterStyle: 'c' })).toMatch(/value="c" id="meterStyle-c" checked/);
  });
});
