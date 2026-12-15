import { describe, expect, it } from 'vitest';
import fixture from '../../src-tauri/tests/fixtures/snapshot.example.json';
import type { AgentState, SessionView, Snapshot } from './contract';
import { ACCESSORIES, assignAccessories, buildLayout, folds, meterWidth, order, RESET_CHIP, stripSnapshot } from './layout';
import { mainSprite, pipSprite, slotHtml } from './render';
import { cardHtml } from './cardView';

const snap = fixture as unknown as Snapshot; // typecheck also proves the shape against contract.ts
const sess = (id: string, state: AgentState, last = 0, sub: SessionView['subagents'] = []): SessionView =>
  ({ ...snap.sessions[0], id, project: id, state, lastEventAtMs: last, subagents: sub, childNeedsYou: false });
const withSessions = (sessions: SessionView[], budgetPx = 440): Snapshot => ({ ...snap, sessions, budgetPx });

it('selects Codex bases and heat strips for Pips and minis, with no stale tint', () => {
  const session = { ...sess('cx', 'typing'), source: 'codex' as const };
  const [slot] = buildLayout(withSessions([session])).slots;
  for (const name of ['typing', 'mini-working']) {
    expect(pipSprite(name, 24, 1, slot.source)).toContain(`sprites/codex/${name}.png`);
    expect(pipSprite(name, 24, 1, slot.source, 3)).toContain(`sprites/codex/tint3-${name}.png`);
    expect(pipSprite(name, 24, 1, 'claude', 2)).toContain(`sprites/tint/tint2-${name}.png`);
  }
  expect(pipSprite('stale', 24, 1, slot.source, 3)).toContain('sprites/codex/stale.png');
});

it('keeps GPT drones and Claude minis in arrival order under a Claude Pip', () => {
  const normal = snap.sessions[0].subagents[0];
  const session = sess('parent', 'running', 0, [
    { ...normal, id: 'a', type: 'gpt:eng-11', state: 'thinking', label: null },
    normal,
    { ...normal, id: 'b', type: 'gpt', state: 'done', label: null },
  ]);
  const [slot] = buildLayout(withSessions([session])).slots;
  const opts = { foldMinis: false, dpr: 1, heat: 0, codexHeat: 0, now: 0, hideTimer: false, react: null, accOn: false, usagePct: 0 };
  const strip = slotHtml(slot, opts);
  const card = cardHtml(session, 0, 1);
  expect(strip).toContain('sprites/running.png');
  for (const html of [strip, card]) {
    expect(html.match(/sprites\/(?:codex\/)?mini-[\w-]+\.png/g)).toEqual([
      'sprites/codex/mini-thinking.png', 'sprites/mini-working.png', 'sprites/codex/mini-done.png',
    ]);
  }
  expect(card).toContain('>Codex · eng-11<');
  expect(card).toContain('>Codex<');
  expect(slotHtml(slot, { ...opts, foldMinis: true })).toContain('title="3 subagents"');
  expect(slotHtml(slot, { ...opts, heat: 1, codexHeat: 2 })).toContain('sprites/codex/tint2-mini-thinking.png');
});

describe('fixture decode', () => {
  it('parses and renders one slot per session with the amber chip', () => {
    const l = buildLayout(snap);
    expect(l.slots).toHaveLength(snap.sessions.length);
    expect(l.slots[0]).toMatchObject({ id: snap.sessions[0].id, state: 'needs-permission', chip: true });
    expect(l.slots[0].minis).toEqual(snap.sessions[0].subagents);
    expect(l.more).toBeNull();
  });
});

describe('accessories', () => {
  const at = (project: string, startedAtMs: number) => ({ ...sess(project, 'typing'), project, startedAtMs });
  const names = Array.from({ length: 6 }, (_, i) => 'proj' + i);
  const ss = names.map((n, i) => at(n, i));
  it('gives two sessions still at home independent accessories', () => {
    const home = ['a', 'b'].map((id, i) => ({ ...at(`#${i + 1} / noahp`, 1), id }));
    const l = buildLayout(withSessions(home));
    expect(l.accs.size).toBe(2);
    expect([...l.accs.keys()]).toEqual(['/1/a', '/1/b']);
    expect(l.slots[0].acc).not.toBe(l.slots[1].acc);
    const moved = [{ ...home[0], project: '#1 / D:' }, { ...home[1], project: 'api' }];
    const next = buildLayout(withSessions(moved), [], l.accs, { '/1/a': 'cap', '/1/b': 'bow', api: 'crown' });
    expect(next.slots.map(s => ACCESSORIES[s.acc])).toEqual(['cap', 'crown']);
    expect(next.accs.has('/1/b')).toBe(false);
  });
  it('collision rule: preferred accessory, else next free; same project shares; kept while live', () => {
    const a = assignAccessories(ss);
    expect(new Set(a.values()).size).toBe(6); // 6 projects, 6 distinct accessories
    expect(assignAccessories([...ss, at('proj0', 99)]).get('proj0')).toBe(a.get('proj0')); // same project shares
    const held = a.get('proj0')!;
    const next = assignAccessories([at('proj0', 0), at('proj0-twin', 1)], new Map([['proj0', held]]));
    expect(next.get('proj0')).toBe(held);
    expect(next.get('proj0-twin')).not.toBe(held);
    const prev = assignAccessories(ss.slice(0, 3));
    expect(assignAccessories(ss, prev).get('proj0')).toBe(prev.get('proj0')); // stable while live
    expect(assignAccessories(ss.slice(1), prev).has('proj0')).toBe(false); // freed once it ends
    expect(ACCESSORIES).toHaveLength(12);
  });
  it('every slot carries its project accessory; the empty placeholder has no session', () => {
    const l = buildLayout(withSessions(ss.slice(0, 3)));
    expect(new Set(l.slots.map(s => s.acc)).size).toBe(3);
    expect(buildLayout(withSessions([])).slots[0].id).toBe('');
  });
  it('group widths: 8 px padding + sprite + 2 px + minis, 10 px between groups', () => {
    const one = { id: 'x', type: 't', state: 'running' as AgentState, tool: null, startedAtMs: 0, label: null };
    const l = buildLayout(withSessions([sess('a', 'typing', 0, [one, { ...one, id: 'y' }]), sess('b', 'thinking')]));
    expect(l.slots.map(s => s.width)).toEqual([8 + 24 + 2 + 28, 8 + 24]);
    expect(l.width).toBe(12 + 70 + 10 + 62 + 10 + 32);
  });
});

describe('Show', () => {
  const busy = sess('busy', 'running');
  const waiting = sess('wait', 'needs-permission');
  const child = { ...busy, id: 'child', childNeedsYou: true };
  it('defaults to Both and reserves the gap only between visible groups', () => {
    const s = withSessions([busy]);
    expect(buildLayout(stripSnapshot(s, 'both'))).toEqual(buildLayout(s));
    expect(buildLayout(stripSnapshot(s))).toMatchObject({ width: 12 + 70 + 10 + 32, hideMeter: false });
    expect(buildLayout(stripSnapshot(s, 'pips'))).toMatchObject({ width: 12 + 32, hideMeter: true, slots: [{ id: 'busy' }] });
    for (const sessions of [[], [busy]]) {
      expect(buildLayout({ ...withSessions(sessions), show: 'usage' })).toMatchObject({
        width: 12 + 70, slots: [], more: null, meterOnly: true, hideMeter: false,
      });
    }
  });
  it('includes only waiting sessions in the Usage chip and its list, including child requests', () => {
    const s = stripSnapshot(withSessions([busy, waiting, child]), 'usage');
    expect(s.sessions.map(x => x.id)).toEqual(['wait', 'child']);
    expect(buildLayout(s)).toMatchObject({
      width: 12 + 70 + 16 + 28, slots: [], more: { count: 2, needsYou: 2 }, meterOnly: false, hideMeter: false,
    });
    expect(buildLayout({ ...s, budgetPx: 125 })).toMatchObject({ width: 12 + 28, hideMeter: true, more: { needsYou: 2 } });
  });
  it('never falls back to a meter in Pips mode, even below a single slot', () => {
    const l = buildLayout(stripSnapshot(withSessions([busy], 40), 'pips'));
    expect(l).toMatchObject({ width: 40, hideMeter: true, meterOnly: false, more: { count: 1 } });
  });
});

describe('layout', () => {
  it('a single subagent keeps its mini when minis fold; two or more fold into a badge', () => {
    const one = { id: 'x', type: 't', state: 'running' as AgentState, tool: null, startedAtMs: 0, label: null };
    const [single, pair] = buildLayout(withSessions([sess('a', 'typing', 0, [one]), sess('b', 'typing', 0, [one, one])])).slots;
    expect(folds(single, true)).toBe(false);
    expect(folds(pair, true)).toBe(true);
    expect(folds(pair, false)).toBe(false);
    expect(single.miniCount).toBe(1);
  });
  it('keeps slots where they were regardless of state; new sessions join on the right by start time', () => {
    const at = (s: SessionView, t: number) => ({ ...s, startedAtMs: t });
    const ss = [at(sess('a', 'asleep'), 4), at(sess('b', 'typing'), 1), at(sess('c', 'needs-permission'), 3), at(sess('d', 'typing'), 2)];
    expect(order(ss).map(s => s.id)).toEqual(['b', 'd', 'c', 'a']);
    expect(order(ss, ['c', 'a']).map(s => s.id)).toEqual(['c', 'a', 'b', 'd']);
  });
  it('a hidden session that needs you takes a visible slot without reordering the rest', () => {
    const ss = ['a', 'b', 'c', 'd', 'e'].map(i => sess(i, 'typing')).concat(sess('f', 'needs-permission'));
    const L = buildLayout(withSessions(ss, 1000));
    expect(L.slots.map(s => s.id)).toEqual(['a', 'b', 'c', 'd', 'f']);
    expect(L.more).toEqual({ count: 1, needsYou: 0 });
  });
  it('caps at 5 slots and folds the rest into +N (amber if hidden one needs you)', () => {
    const ss = ['a', 'b', 'c', 'd', 'e'].map(i => sess(i, 'typing')).concat(sess('f', 'stale'));
    expect(buildLayout(withSessions(ss, 1000)).more).toEqual({ count: 1, needsYou: 0 });
  });
  it.each([[130, 2, true], [160, 2, true], [220, 4, true], [440, 5, false]])('keeps waiting sessions ahead of the meter at %i px', (budget, visible, noMeter) => {
    const ss = ['a', 'b', 'c', 'd', 'e', 'f'].map(i => sess(i, 'needs-permission'));
    const L = buildLayout(withSessions(ss, budget));
    expect(L.slots.length).toBeGreaterThanOrEqual(1);
    expect(L.width).toBeLessThanOrEqual(budget);
    expect(L.slots).toHaveLength(visible);
    expect(L.hideMeter).toBe(noMeter);
    expect(L.more).toEqual({ count: 6 - visible, needsYou: 6 - visible });
  });
  it('folds minis before sessions as the budget shrinks', () => {
    const one = { id: 'x', type: 't', state: 'running' as AgentState, tool: null, startedAtMs: 0, label: null };
    const sub = [one, { ...one, id: 'y' }];
    const ss = ['a', 'b', 'c', 'd', 'e'].map(i => sess(i, 'typing', 0, sub));
    const L = (b: number) => buildLayout(withSessions(ss, b));
    expect(L(1000)).toMatchObject({ foldMinis: false, hideReset: false });
    expect(L(440)).toMatchObject({ foldMinis: true });
    expect(L(440).slots).toHaveLength(5);
    const tiny = L(250);
    expect(tiny.slots.length).toBeLessThan(5);
    expect(tiny.more).not.toBeNull();
  });
  it('shows one sleeping placeholder with zero sessions', () => {
    expect(buildLayout(withSessions([])).slots[0]).toMatchObject({ id: '', state: 'asleep' });
  });
});

describe('strip groups', () => {
  it('keeps the same compact width for short and long project names and the placeholder', () => {
    for (const sessions of [[], [sess('api', 'typing')], [sess('a very long project name', 'typing')]]) {
      const l = buildLayout(withSessions(sessions, 124));
      expect(l.slots[0]).toMatchObject({ width: 32 });
      expect(l).toMatchObject({ foldMinis: false, hideReset: false, width: 124 });
    }
  });
  it('fits mixed sizes in one row and budgets the whole folded count', () => {
    const group = (models: string[], budget: number) => buildLayout(withSessions([sess('a', 'typing', 0,
      models.map((model, i) => ({ ...snap.sessions[0].subagents[0], id: String(i), model })))], budget));
    const mixed = ['haiku', 'sonnet', 'opus'];
    expect(group(mixed, 168)).toMatchObject({ foldMinis: false, width: 168, slots: [{ width: 76 }] });
    expect(group(mixed, 167)).toMatchObject({ foldMinis: true, width: 151, slots: [{ width: 59 }] });
    expect(group(Array(12).fill('opus'), 158)).toMatchObject({ foldMinis: true, width: 158, slots: [{ miniCount: 12, width: 66 }] });
    expect(group(['opus'], 144).slots[0].width).toBe(52);
    expect(folds(group(['haiku', 'haiku'], 146).slots[0], true)).toBe(false);
  });
});

describe('shrink ladder', () => {
  const three = ['a', 'b', 'c'].map(id => sess(id, 'typing'));
  const at = (budgetPx: number) => buildLayout(withSessions(three, budgetPx));
  it.each([['a', 70, 70], ['b', 83, 83], ['c', 28, 64], ['d', 48, 96]] as const)('only reserves a second lane in %s when Codex is recent', (style, single, paired) => {
    expect(meterWidth(style, false, false)).toBe(single);
    expect(meterWidth(style, true, false)).toBe(paired);
    expect(meterWidth(style, false, true)).toBe(single + 44);
    expect(meterWidth(style, true, true)).toBe(paired + 44);
  });
  it('the reset chip only costs width from 70% and is the first thing dropped', () => {
    const hot = { ...withSessions(three, 1000), usage: { ...snap.usage, fiveHour: { ...snap.usage.fiveHour!, pct: 80, resetsAtMs: Date.now() + 3600_000 } } };
    expect(buildLayout(hot).width - buildLayout({ ...hot, budgetPx: 1000, usage: snap.usage }).width).toBe(RESET_CHIP);
    expect(buildLayout({ ...hot, budgetPx: 208 + RESET_CHIP - 1 }).hideReset).toBe(true);
  });
  it('never exceeds the budget, from full down to meter only', () => {
    for (let b = 0; b <= 440; b++) expect(at(b).width).toBeLessThanOrEqual(b);
  });
  it.each([
    // budget, visible Pips, hidden count on chip, compact meter
    [208, 3, null, false],
    [207, 2, 1, true],
    [204, 2, 1, true],
    [203, 1, 2, true],
    [162, 1, 2, true],
    [161, 1, null, true],
    [124, 1, null, true],
    [123, 0, null, false],
    [82, 0, null, false],
    [81, 0, null, true],
  ] as const)('fits the correct step at %i px', (budget, visible, count, compact) => {
    const l = at(budget);
    expect(l.slots).toHaveLength(visible);
    expect(l.more?.count ?? null).toBe(count);
    expect(l.meterOnly).toBe(visible === 0);
    expect(l.hideReset).toBe(compact);
  });
  it('counts the mini on the last Pip before switching to meter only', () => {
    const busy = { ...snap.sessions[0], state: 'typing' as AgentState };
    expect(buildLayout(withSessions([busy], 140)).slots).toHaveLength(1);
    expect(buildLayout(withSessions([busy], 139)).meterOnly).toBe(true);
  });
  it('a lone waiting session outlives the meter', () => {
    const l = buildLayout(withSessions([{ ...snap.sessions[0], state: 'needs-permission' }], 60));
    expect(l).toMatchObject({ hideMeter: true, meterOnly: false });
    expect(l.slots).toHaveLength(1);
    expect(l.width).toBeLessThanOrEqual(60);
  });
});

describe('decoration rule: one per sprite, flame > accessory > pack, none while amber', () => {
  const o = { dpr: 1, heat: 0, react: null, usagePct: 0 };
  const slot = (p: Partial<ReturnType<typeof buildLayout>['slots'][0]>) => ({ ...buildLayout(withSessions([sess('a', 'typing')])).slots[0], ...p });
  const decos = (html: string) => ['flame.png', '/ctx/', 'acc/'].filter(d => html.includes(d)).length;
  it('flame wins, then accessory, then pack', () => {
    expect(mainSprite(slot({ hot: true, ctx: 3 }), 1, { ...o, usagePct: 95 })).toContain('flame.png');
    expect(decos(mainSprite(slot({ hot: true, ctx: 3 }), 1, { ...o, usagePct: 95 }))).toBe(1);
    expect(decos(mainSprite(slot({ ctx: 2 }), 1, o))).toBe(1);
    expect(mainSprite(slot({ ctx: 2 }), 1, o)).toContain('acc/');
    expect(mainSprite(slot({ ctx: 2 }), null, o)).toContain('ctx/pack2'); // no accessory: the pack shows
  });
  it('amber wears nothing; robots get a battery, no flame, no sweat', () => {
    expect(decos(mainSprite(slot({ chip: true, ctx: 3, hot: true }), 1, { ...o, usagePct: 95 }))).toBe(0);
    const r = mainSprite(slot({ source: 'codex', bat: 2, hot: true }), null, { ...o, heat: 3, usagePct: 99 });
    expect(r).toContain('codex/ctx/pack2');
    expect(r).not.toMatch(/flame|sweat|pant/);
  });
});

it('keeps the notch strip narrow: no reset time, one Pip', () => {
  const s = withSessions([sess('a', 'typing'), sess('b', 'needs-permission'), sess('c', 'done')], 300);
  const lay = buildLayout({ ...s, dock: { edge: 'top', side: 'left', notch: [209, 38] } }, [], undefined, {}, s.usage.fetchedAtMs ?? 0, 'a');
  expect(lay.hideReset).toBe(true);
  expect(lay.slots.map(x => x.id)).toEqual(['b']); // the one that needs you
  expect(lay.more?.count).toBe(2);
});
