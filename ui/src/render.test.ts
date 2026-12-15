import { expect, it } from 'vitest';
import fixture from '../../src-tauri/tests/fixtures/snapshot.example.json';
import type { AgentState, Snapshot } from './contract';
import { buildLayout, type Slot } from './layout';
import { slotHtml } from './render';

const snap = fixture as unknown as Snapshot;
const options = { foldMinis: false, dpr: 1, heat: 3, codexHeat: 3, now: 60_000, hideTimer: false, react: null, accOn: true, usagePct: 99 };
function slot(state: AgentState, overrides: Partial<Slot> = {}) {
  const session = { ...snap.sessions[0], state, burnHot: true, contextPct: 99, waitingSinceMs: 0 };
  return { ...buildLayout({ ...snap, sessions: [session] }).slots[0], ...overrides };
}

it.each([
  ['needs-permission', 'need', 'Needs permission'],
  ['error', 'error', 'Error'],
  ['done', 'done', 'Done'],
] as const)('%s keeps the provider pose and badge free of usage cues', (state, kind, label) => {
  for (const source of ['claude', 'codex'] as const) {
    const s = slot(state, { source, sweat: true });
    for (const hot of [true, false]) {
      const html = slotHtml({ ...s, hot }, options);
      expect(html).toContain(`class="ag ${kind}"`);
      expect(html).toContain(`aria-label="${label}"`);
      expect(html).toContain(`sprites/${source === 'codex' ? 'codex/' : ''}${state}.png`);
      expect(html).not.toMatch(/tint|sweat|pant|flame|pack/);
      expect(html.includes('sprites/acc/')).toBe(source === 'claude' && kind !== 'need');
    }
  }
});

it('never prints the project name under a Pip', () => {
  for (const state of ['typing', 'needs-permission'] as const) {
    expect(slotHtml(slot(state), options)).not.toMatch(/caption|api-server/);
  }
});

it.each([1, 2])('sizes strip minis by model at %ix and keeps GPT and unknown models medium', dpr => {
  const s = slot('typing');
  const minis = ['haiku', 'sonnet', 'claude-opus-4-6', 'unknown'].map(model => ({ ...s.minis[0], model }));
  const sizes = (overrides: Partial<Slot>) => slotHtml({ ...s, minis, miniCount: 4, ...overrides }, { ...options, dpr })
    .split('class="minis"')[1].match(/--px:\d+px/g);
  expect(sizes({})).toEqual(['--px:10px', '--px:14px', '--px:18px', '--px:14px']);
  expect(sizes({ source: 'codex' })).toEqual(Array(4).fill('--px:14px'));
  expect(sizes({ minis: [{ ...minis[2], type: 'gpt:worker' }] })).toEqual(['--px:14px']);
});

it('keeps the timer, child alert and unread sign alongside state badges', () => {
  const s = slot('needs-permission');
  const folded = slotHtml({ ...s, minis: [...s.minis, ...s.minis], miniCount: 2 }, { ...options, foldMinis: true });
  expect(folded).toContain('>1m<');
  expect(folded).toContain('sprites/mini-working.png');
  expect(slotHtml(slot('error', { childDot: true }), options)).toContain('class="dot"');
  expect(slotHtml(slot('done', { unseen: true }), options)).toContain('seen/sign-done.png');
});

it.each(['typing', 'searching', 'running', 'thinking', 'asleep'] as const)('%s retains heat and decorations without a badge', state => {
  const html = slotHtml(slot(state), options);
  expect(html).not.toContain('state-badge');
  for (const file of [`tint3-${state}`, 'overlay-sweat', `pant-${state}`, 'flame']) expect(html).toContain(file + '.png');
  expect(slotHtml(slot(state, { hot: false }), { ...options, accOn: false })).toContain(`ctx/pack3-${state}.png`);
});

it('leaves stale grey without a badge or pack', () => {
  const html = slotHtml(slot('stale', { hot: false }), options);
  expect(html).toContain('sprites/stale.png');
  expect(html).not.toMatch(/state-badge|pack|pant/);
});
