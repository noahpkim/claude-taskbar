import { describe, expect, it, vi } from 'vitest';
import fixture from '../../src-tauri/tests/fixtures/snapshot.example.json';
import type { Snapshot, Stats, UsageView } from './contract';
import { codexStale, codexTip, fmtDuration, meter, meterModel, recentCodex } from './usage';
import { cardHtml, subagentName, subagentNames } from './cardView';
import { statsHtml } from './statsView';
import { meterHtml } from './render';
import { buildLayout, publishAccessories, RESET_CHIP } from './layout';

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
    expect(h).toContain('Click to answer in the terminal');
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
    expect(cardHtml(s, 0, 1, { tokens: 1_240_000, estCostUsd: 3.824, messages: 5 })).toContain('1.2M tokens · $3.82 est.');
    expect(cardHtml(s, 0, 1)).not.toContain('tokens');
  });
  it('adopted sessions say elapsed is unknown', () => {
    expect(cardHtml({ ...snap.sessions[0], adopted: true, canFocus: false, state: 'thinking' }, 0, 1)).toContain('elapsed unknown');
  });
});

describe('stats popover', () => {
  const stats: Stats = {
    dayStartMs: new Date(2026, 11, 9, 12).getTime(), sessions: 7, messages: 63, tokens: { input: 1, output: 2, cacheRead: 3, cacheWrite: 4, total: 3_800_000 },
    estCostUsd: 11.456, daily: [2_100_000, 3_400_000, 0, 1_200_000, 5_600_000, 4_300_000, 3_800_000], weekTokens: 20_400_000, weekEstCostUsd: 61.84,
    streakDays: 12, unpricedModels: [], priceTableVersion: 'x', computing: false, bySession: {},
  };
  it('pairs both plans with their own limits, reset times and meter markers', () => {
    const window = (pct: number, hour: number) => ({ pct, precise: pct, resetsAtMs: new Date(2026, 11, 14, hour).getTime() });
    const h = statsHtml(stats, { ...snap.usage, fiveHour: window(42, 9), sevenDay: window(18, 10) },
      { ...codexUsage, fiveHour: window(78, 11), sevenDay: window(95, 15) });
    expect(h).toMatch(/mk claude.*Claude.*5-hour.*42%.*resets Mon 9 am.*Weekly.*18%.*resets Mon 10 am/);
    expect(h).toMatch(/mk codex.*GPT \(Codex\).*limit warn.*5-hour.*78%.*resets Mon 11 am.*limit crit.*Weekly.*95%.*resets Mon 3 pm.*Claude today/);
    expect(h).not.toContain('updated');
  });
  it('explains the weekly tick in the popover and actual meter title', () => {
    const legend = 'Bar = 5-hour use · tick = weekly use';
    expect(statsHtml(stats, snap.usage)).toContain(legend);
    expect(meterHtml(snap, 'a', false, now)).toContain(legend);
  });
  it('distinguishes missing, partial and stale observations', () => {
    expect(statsHtml(stats, snap.usage, null)).toContain('No Codex usage yet');
    const cx = { ...codexUsage, stale: true, ageMs: 720_000, sevenDay: null };
    expect(statsHtml(stats, undefined, cx)).toMatch(/Usage unavailable.*GPT.*updated 12m ago.*42%.*Weekly.*N\/A/);
    expect(statsHtml(stats, snap.usage, { ...cx, fiveHour: null })).toContain('No Codex usage yet');
  });
  it('renders today, seven day bars (today highlighted, titled), and the week totals', () => {
    const h = statsHtml(stats);
    expect(h).toContain('<b>7</b><span>sessions</span>');
    expect(h).toContain('3.8M');
    expect(h).toContain('$11.46');
    expect(h).toContain('12-day streak');
    expect(h.match(/class="dy"/g)).toHaveLength(7);
    expect(h.match(/class="pk"/g)).toHaveLength(1);
    expect(h).toMatch(/class="pk"[^>]*title="Wed: 3\.8M tokens"/); // 9 Dec 2026 is a Wednesday
    expect(h).toMatch(/title="Fri: 3\.4M tokens"/);
    expect(h).toContain('20.4M tokens');
    expect(h).toContain('$61.84 est.');
    expect(h).not.toContain('Messages by hour');
  });
  it('omits the streak when zero', () => {
    expect(statsHtml({ ...stats, streakDays: 0 })).not.toContain('streak');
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
  it('reserves exactly the reset chip of the highest visible 5h window, Claude first on ties', () => {
    const width = (s: Snapshot) => buildLayout({ ...s, budgetPx: 1000 }, [], undefined, {}, now).width;
    const both = { ...at(42), codexUsage: high };
    expect(width(both) - width(at(42))).toBe(8 + RESET_CHIP);
    expect(meterModel({ ...at(75), codexUsage: high }, now)).toMatchObject({ big: 95, chip: '10m' });
    expect(meterModel({ ...at(95), codexUsage: high }, now).chip).toBe('1h 12m');
    const unknown = { ...at(75), codexUsage: { ...high, fiveHour: { ...high.fiveHour, resetsAtMs: null } } };
    expect(meterModel(unknown, now).chip).toBe('');
    expect(width(unknown)).toBe(width(at(42)) + 8);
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
  it.each(['a', 'c', 'd'])('marks both providers in %s only while Codex is recent', style => {
    const both = { ...at(20), codexUsage };
    const html = meterHtml(both, style, false, now);
    expect(html).toContain(style === 'c' ? 'class="mk claude"' : 'class="mk claude dim"');
    expect(html).toContain('class="mk codex"');
    expect(meterHtml(both, style, false, now + 5 * 3600_000)).not.toContain('class="mk ');
  });
  it.each(['a', 'd'])('unavailable in %s uses the same value slot as the percentage number', style => {
    const unavailable = { ...snap, codexUsage: null, usage: { ...snap.usage, status: 'unavailable', fiveHour: null, reason: 'network' } } as const;
    expect(meterHtml(unavailable, style, false, now)).toContain('<span class="num"><b>--</b></span>');
    expect(meterHtml(at(42), style, false, now)).toContain('<span class="num"><b>42</b><i>%</i></span>');
  });
});
