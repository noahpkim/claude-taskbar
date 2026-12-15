import { describe, expect, it, vi } from 'vitest';
import fixture from '../../src-tauri/tests/fixtures/snapshot.example.json';
import type { Snapshot, Stats, UsageView } from './contract';
import { codexStale, codexTip, fmtDuration, meter, meterModel, recentCodex } from './usage';
import { cardHtml, subagentName, subagentNames } from './cardView';
import { statsHtml } from './statsView';
import { meterHtml } from './render';
import { buildLayout, cardHeight, publishAccessories, RESET_CHIP, stripSnapshot } from './layout';

const snap = fixture as unknown as Snapshot;
const now = snap.usage.fetchedAtMs!;
const codexUsage = { ...snap.usage, observedAtMs: now, ageMs: 0, stale: false };

describe('usage meter', () => {
  it('shows Codex only for observations in the last five hours', () => {
    const s = { ...snap, codexUsage };
    expect(recentCodex({ ...snap, codexUsage: null }, now)).toBeNull();
    expect(recentCodex(s, now - 1)).toBeNull();
    expect(recentCodex(s, now)).toBe(codexUsage);
    expect(recentCodex(s, now + 5 * 3600_000 - 1)).toBe(codexUsage);
    expect(recentCodex(s, now + 5 * 3600_000)).toBeNull();
    expect(codexTip(codexUsage, now + 120_000)).toMatch(/42% used, resets .+\nWeekly limit: 18% used, resets .+\nas of 2m ago/);
  });
  it('formats the countdown and ticks down with the clock', () => {
    expect(fmtDuration(72 * 60_000)).toBe('1h 12m');
    expect(fmtDuration(26 * 3600_000)).toBe('1d 2h');
    expect(meter(snap.usage, now).reset).toBe(fmtDuration(snap.usage.fiveHour!.resetsAtMs! - now));
    expect(meter(snap.usage, now + 60_000).reset).not.toBe(meter(snap.usage, now).reset);
  });
  it('levels at 70 and 90 and puts both limits in the tooltip', () => {
    const at = (pct: number) => ({ ...snap.usage, fiveHour: { ...snap.usage.fiveHour!, pct } });
    expect([at(69), at(70), at(90)].map(u => meter(u, now).level)).toEqual(['', 'warn', 'crit']);
    expect(meter(snap.usage, now).tip).toMatch(/5-hour limit: 42% used, resets .*\nWeekly limit: 18% used, resets /);
  });
  it('run-out forecast: only when it comes before the reset; strip line only within 60 min', () => {
    const H = 3600_000;
    const at = (full: number | null) => ({ ...snap.usage, fiveHour: { pct: 60, precise: 60, resetsAtMs: now + 4 * H }, fiveHourFullAtMs: full });
    expect(meter(at(null), now).tip).not.toContain('run out');
    const far = meter(at(now + 3 * H), now);
    expect(far.tip).toMatch(/\nAt your current rate you'll run out around .+, before the reset at /);
    expect(far.soon).toBe('');
    expect(meter(at(now + 38 * 60_000), now).soon).toBe('38m');
    const afterReset = meter(at(now + 5 * H), now);
    expect(afterReset.tip).not.toContain('run out');
    expect(afterReset.soon).toBe('');
    expect(meter(at(now - 1000), now).soon).toBe('');
  });
  it('unavailable shows the retry countdown, or last-updated when unknown', () => {
    const u: UsageView = { status: 'unavailable', reason: 'network', fiveHour: null, sevenDay: null, fetchedAtMs: now - 12 * 60_000, nextPollAtMs: now + 4 * 60_000, fiveHourFullAtMs: null, ageMs: null };
    expect(meter(u, now)).toMatchObject({ na: true, line2: 'retrying in 4 min', tip: "Couldn't reach Anthropic. Last updated 12 min ago." });
    expect(meter({ ...u, nextPollAtMs: null }, now).line2).toBe('last updated 12 min ago');
  });
});

describe('hover card', () => {
  it('shows the accessory only for an opted-in Claude session', () => {
    const stored = new Map<string, string>();
    vi.stubGlobal('localStorage', { getItem: (key: string) => stored.get(key) ?? null, setItem: (key: string, value: string) => stored.set(key, value) });
    try {
      const claude = { ...snap.sessions[0], source: 'claude' as const };
      const picks = new Map([[claude.project, 0]]);
      expect(cardHtml(claude, now, 1)).not.toContain('class="ai"');
      publishAccessories(picks, false);
      expect(cardHtml(claude, now, 1)).not.toContain('class="ai"');
      publishAccessories(picks, true);
      expect(cardHtml(claude, now, 1)).toContain('class="ai"');
      expect(cardHtml({ ...claude, source: 'codex' }, now, 1)).not.toContain('class="ai"');
    } finally {
      vi.unstubAllGlobals();
    }
  });
  it('labels Codex sessions and uses their minis', () => {
    const session = { ...snap.sessions[0], source: 'codex' as const };
    const h = cardHtml(session, now, 1);
    expect(h).toContain('>Codex</small>');
    expect(h).toContain('sprites/codex/mini-working.png');
  });
  it('shows project, pending tool, elapsed, subagents; no context row when unknown', () => {
    const h = cardHtml(snap.sessions[0], snap.sessions[0].lastEventAtMs, 2);
    expect(h).toContain('api-server');
    expect(h).toContain('needs you');
    expect(h).toContain('Bash npm test');
    expect(h).toContain('Find usage of the poller');
    expect(h).not.toContain('context');
    expect(h).toContain('Click to answer');
    expect(h).not.toContain('cache');
  });
  it('names subagent rows: label first, prettified type otherwise, numbers only identical text', () => {
    const s = (type: string, label: string | null = null) => ({ type, label });
    expect(subagentName(s('general-purpose'))).toBe('Agent');
    expect(subagentName(s('explore'))).toBe('Explore');
    expect(subagentName(s('Plan'))).toBe('Plan');
    expect(subagentName(s('code-reviewer'))).toBe('Code Reviewer');
    expect(subagentName(s('explore', 'Search auth middleware'))).toBe('Search auth middleware');
    expect(subagentNames([s('explore', 'A'), s('explore', 'B')])).toEqual(['A', 'B']);
    expect(subagentNames([s('explore'), s('explore'), s('plan')])).toEqual(['Explore 1', 'Explore 2', 'Plan']);
    const h = cardHtml({ ...snap.sessions[0], subagents: [{ ...snap.sessions[0].subagents[0], label: 'Search auth middleware' }] }, 0, 1);
    expect(h).toContain('title="Search auth middleware"');
  });
  it('shows per-session tokens and cost only when known', () => {
    const s = snap.sessions[0];
    expect(cardHtml(s, 0, 1, { tokens: 1_240_000, estCostUsd: 3.824, messages: 5 })).toContain(' · $3.82</div>');
    expect(cardHtml(s, 0, 1)).not.toContain('$');
  });
  it('adopted sessions say they started before the widget; no hint unless it needs you', () => {
    const h = cardHtml({ ...snap.sessions[0], adopted: true, canFocus: false, state: 'thinking' }, 0, 1);
    expect(h).toContain('>started before widget</div>');
    expect(h).not.toContain('class="hint"');
  });
  it('caps subagent rows at 4 with a +N more line and sizes the window to match', () => {
    const s = snap.sessions[0], a = s.subagents[0];
    const six = { ...s, state: 'thinking' as const, tool: null, pending: null, subagents: Array.from({ length: 6 }, (_, i) => ({ ...a, id: `x${i}` })) };
    const h = cardHtml(six, 0, 1);
    expect(h.match(/class="t"/g)).toHaveLength(4);
    expect(h).toContain('+2 more');
    expect(cardHeight(six)).toBe(62 + 5 + 22 * 5);
    expect(cardHeight({ ...six, subagents: [] })).toBe(62);
  });
});

describe('stats popover', () => {
  const stats: Stats = {
    dayStartMs: new Date(2026, 11, 14).getTime(), sessions: 7, messages: 63, tokens: { input: 1, output: 2, cacheRead: 3, cacheWrite: 4, total: 3_800_000 },
    estCostUsd: 11.456, daily: [2_100_000, 3_400_000, 0, 1_200_000, 5_600_000, 4_300_000, 3_800_000], weekTokens: 20_400_000, weekEstCostUsd: 61.84,
    streakDays: 12, unpricedModels: [], priceTableVersion: 'x', computing: false, bySession: {},
  };
  it('pairs each provider marker with its 5-hour bar, reset and weekly limit', () => {
    const limit = (pct: number, reset: Date) => ({ pct, precise: pct, resetsAtMs: reset.getTime() });
    const tomorrow = new Date(2026, 11, 15, 1);
    const weekday = tomorrow.toLocaleDateString([], { weekday: 'short' });
    vi.useFakeTimers({ toFake: ['Date'] });
    try {
      vi.setSystemTime(new Date(2026, 11, 14, 22));
      const h = statsHtml(stats,
        { ...snap.usage, fiveHour: limit(78, new Date(2026, 11, 14, 23, 15)), sevenDay: limit(95, new Date(2026, 11, 19, 16)) },
        { ...codexUsage, fiveHour: limit(91, tomorrow), sevenDay: limit(72, new Date(2026, 11, 20, 17)) });
      const [claude, gpt] = h.split('</section>');
      expect(claude).toMatch(/class="pv p-claude warn".*class="nm">Claude<\/span><b>78%<\/b>/);
      expect(claude).toContain('<div class="bar"><i style="width:78%"></i></div>');
      expect(claude).toMatch(/<span>resets 11:15 pm<\/span><span class="crit" title="Weekly limit resets [^"]+">week 95%<\/span>/);
      expect(gpt).toMatch(/class="pv p-codex crit".*class="nm">Codex<\/span><b>91%<\/b>/);
      expect(gpt).toContain('<div class="bar"><i style="width:91%"></i></div>');
      expect(gpt).toContain(`<span>resets ${weekday} 1 am</span>`);
      expect(gpt).toMatch(/<span class="warn" title="Weekly limit resets [^"]+">week 72%<\/span>/);
    } finally {
      vi.useRealTimers();
    }
  });
  it('distinguishes missing, partial and stale observations', () => {
    const missing = statsHtml(stats, { ...snap.usage, status: 'unavailable', fiveHour: null, sevenDay: null }, null);
    expect(missing).toMatch(/Claude<\/span><div class="st">Usage unavailable<\/div>/);
    expect(missing).toMatch(/Codex<\/span><div class="st">No Codex usage yet<\/div>/);
    const cx = { ...codexUsage, stale: true, ageMs: 720_000, sevenDay: null };
    const [, gpt] = statsHtml(stats, snap.usage, cx).split('</section>');
    expect(gpt).toMatch(/Codex<\/span><b>42%<\/b>.*<span>updated 12m ago<\/span>/);
    expect(gpt).not.toContain('week ');
  });
  it('renders one Today line with sessions (tokens on hover) and the estimated cost', () => {
    const h = statsHtml(stats);
    expect(h.split('</section>').slice(2)).toEqual([
      '<div class="hd st today"><span>Claude today</span><span><span title="3.8M tokens">7 sessions</span> · <span title="API-equivalent estimate, not your bill">$11.46 est.</span></span></div>',
    ]);
  });
  it('lists unpriced models inside the cost title', () => {
    const h = statsHtml({ ...stats, unpricedModels: ['custom "preview"', 'local & partner'] });
    expect(h).toContain('title="API-equivalent estimate, not your bill; excludes custom &quot;preview&quot;, local &amp; partner">$11.46');
  });
});

describe('stale marking', () => {
  const ok = snap.usage;
  it('stale usage reports its age from fetchedAtMs, which keeps ticking', () => {
    const u: UsageView = { ...ok, status: 'stale', fetchedAtMs: now - 12 * 60_000 };
    expect(meter(u, now)).toMatchObject({ stale: true, age: '12m' });
    expect(meter(u, now + 3 * 60_000).age).toBe('15m');
    expect(meter({ ...ok, status: 'ok' }, now).stale).toBe(false);
  });
  it('codex is stale after 10 minutes', () => {
    expect(codexStale(codexUsage, now + 9 * 60_000)).toBe(false);
    expect(codexStale(codexUsage, now + 11 * 60_000)).toBe(true);
  });
});

describe('meter model', () => {
  const at = (pct: number, resetMin = 72): Snapshot => ({ ...snap, codexUsage: null, usage: { ...snap.usage, status: 'ok', fiveHour: { pct, precise: pct, resetsAtMs: now + resetMin * 60_000 } } });
  const high = { ...codexUsage, fiveHour: at(95, 10).usage.fiveHour! };
  it('drops the reset before the waiting chip in Usage mode and keeps the selected meter style', () => {
    const s = stripSnapshot({ ...at(42), codexUsage: high, sessions: [snap.sessions[0]] }, 'usage');
    const width = 12 + 70 + 16 + 28;
    expect(buildLayout(s, [], undefined, {}, now)).toMatchObject({ width: width + RESET_CHIP, hideReset: false });
    expect(buildLayout({ ...s, budgetPx: width }, [], undefined, {}, now)).toMatchObject({
      width, hideReset: true, hideMeter: false, more: { count: 1, needsYou: 1 },
    });
    expect(buildLayout(s, [], undefined, {}, now, 'c').width).toBe(12 + 64 + 16 + 28 + RESET_CHIP);
  });
  it('reserves exactly the reset chip of the highest visible 5h window, Claude first on ties', () => {
    const width = (s: Snapshot) => buildLayout({ ...s, budgetPx: 1000 }, [], undefined, {}, now).width;
    const both = { ...at(42), codexUsage: high };
    expect(width(both) - width(at(42))).toBe(RESET_CHIP);
    expect(meterModel({ ...at(75), codexUsage: high }, now)).toMatchObject({ big: 95, chip: '10m' });
    expect(meterModel({ ...at(95), codexUsage: high }, now).chip).toBe('1h 12m');
    const unknown = { ...at(75), codexUsage: { ...high, fiveHour: { ...high.fiveHour, resetsAtMs: null } } };
    expect(meterModel(unknown, now).chip).toBe('');
    expect(width(unknown)).toBe(width(at(42)));
  });
  it('keeps Codex resets and weekly details alongside a Claude error', () => {
    const m = meterModel({ ...snap, usage: { ...snap.usage, status: 'unavailable', reason: 'no-token', fetchedAtMs: null, fiveHour: null, sevenDay: null }, codexUsage: high }, now);
    expect(m).toMatchObject({ big: 95, chip: '10m' });
    expect(m.tip).toMatch(/No Claude sign-in found\.\nCodex 5h  95%  resets .+\nCodex 7d  18%/);
  });
  it('dims the number and pill with the driver while lanes and rings age independently', () => {
    const oldCx = { ...at(75), codexUsage: { ...high, observedAtMs: now - 720_000 } };
    expect(meterModel(oldCx, now).tip).toContain('Codex last updated 12m ago');
    expect(meterHtml(oldCx, 'd', false, now)).toMatch(/class="use d stale"[^]*class="ln"[^]*class="ln stale"/);
    expect(meterHtml(oldCx, 'c', false, now)).toMatch(/class="use c"[^]*class="ring"[^]*class="ring stale"/);
    const oldClaude: Snapshot = { ...oldCx, usage: { ...oldCx.usage, status: 'stale' }, codexUsage: high };
    expect(meterHtml(oldClaude, 'a', false, now)).toMatch(/class="use a"[^]*class="ln stale"[^]*class="ln"/);
    expect(meterHtml(oldClaude, 'c', false, now)).toMatch(/class="ring stale"[^]*class="ring"/);
    expect(meterHtml({ ...oldClaude, codexUsage }, 'd', false, now)).toContain('class="use d stale"');
  });
  it('shows the reset chip from 70%, separating units with a space', () => {
    expect(meterModel(at(69), now).chip).toBe('');
    expect(meterModel(at(70, 41), now).chip).toBe('41m');
    expect(meterModel(at(70, 70), now).chip).toBe('1h 10m');
    expect(meterModel(at(70, 52 * 60), now).chip).toBe('2d 4h');
  });
  it('the big number is the worst visible 5h value; the Codex lane exists only when recent', () => {
    const cx = { ...codexUsage, fiveHour: { pct: 88, precise: 88, resetsAtMs: null }, sevenDay: null };
    const m = meterModel({ ...at(42), codexUsage: cx }, now);
    expect(m.big).toBe(88);
    expect(m.lanes.map(l => l.kind)).toEqual(['claude', 'codex']);
    expect(meterModel(at(42), now).lanes).toHaveLength(1);
  });
  it.each(['a', 'c', 'd'])('colours each provider in %s and drops Codex once it is old', style => {
    const both = { ...at(20), codexUsage };
    const k = style === 'c' ? 'fl' : 'bar';
    expect(meterHtml(both, style, false, now)).toMatch(new RegExp(`class="${k} claude[^"]*".*class="${k} codex`));
    expect(meterHtml(both, style, false, now + 5 * 3600_000)).not.toContain(`${k} codex`);
    expect(meterHtml(both, style, false, now)).not.toContain('class="mk');
  });
  it.each(['a', 'd'])('unavailable in %s uses the same value slot as the percentage number', style => {
    const unavailable = { ...snap, codexUsage: null, usage: { ...snap.usage, status: 'unavailable', fiveHour: null, reason: 'network' } } as const;
    expect(meterHtml(unavailable, style, false, now)).toContain('<span class="num claude"><b>--</b></span>');
    expect(meterHtml(at(42), style, false, now)).toContain('<span class="num claude"><b>42</b><i>%</i></span>');
  });
  it('treats a window whose reset time has passed as reset: 0%, no countdown, still dimmed', () => {
    const old: Snapshot = { ...snap, usage: { ...snap.usage, status: 'stale', fiveHour: { pct: 94, precise: 94, resetsAtMs: now - 1 }, fiveHourFullAtMs: now + 60_000 },
      codexUsage: { ...codexUsage, fiveHour: { pct: 32, precise: 32, resetsAtMs: now + 3600_000 }, sevenDay: null } };
    const m = meterModel(old, now);
    expect(m).toMatchObject({ big: 32, chip: '', stale: false });
    expect(m.lanes[0]).toMatchObject({ pct: 0, level: '', stale: true });
    expect(m.tip).toContain('Claude 5h  0%\n');
    expect(m.tip).not.toContain('94%');
    expect(meter(old.usage, now)).toMatchObject({ pct: 0, reset: '', soon: '', stale: true });
    expect(meter(old.usage, now).tip).toContain('5-hour limit: 0% used\n');
    expect(meterModel({ ...old, codexUsage: null }, now)).toMatchObject({ big: 0, chip: '', stale: true });
    expect(meterModel({ ...old, codexUsage: null }, now - 2).big).toBe(94);
  });
});

it('tints the big number with the provider that drives it', () => {
  const cx = { ...snap.codexUsage!, observedAtMs: Date.now(), fiveHour: { pct: 99, precise: 99, resetsAtMs: null } };
  expect(meterHtml({ ...snap, codexUsage: cx }, 'a', false, Date.now())).toContain('<span class="num cx"><b>99</b>');
});
