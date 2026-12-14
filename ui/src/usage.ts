// Pure formatting for the usage meter (strip text and tooltip).
import type { CodexUsage, Snapshot, UsageView, UsageWindow } from './contract';

export interface Meter {
  na: boolean; stale: boolean; // stale: the numbers are old; dim them and say how old
  age: string;              // stale: "12m", re-derived from fetchedAtMs so it ticks between snapshots
  pct: number; level: '' | 'warn' | 'crit';
  reset: string;            // "1h 12m", ticks with `now`
  soon: string;             // forecast when the limit is under an hour away ("38m"), else ''
  line2: string;            // unavailable: second line
  tip: string;
}

export const meterLegend = 'Bar = 5-hour use · tick = weekly use';

/** Meter colour band shared by the strip and the stats popover. */
export const level = (pct: number): '' | 'warn' | 'crit' => (pct >= 90 ? 'crit' : pct >= 70 ? 'warn' : '');

export function fmtDuration(ms: number): string {
  const m = Math.max(0, Math.round(ms / 60000));
  return m >= 1440 ? `${Math.floor(m / 1440)}d ${Math.floor((m % 1440) / 60)}h` : m >= 60 ? `${Math.floor(m / 60)}h ${m % 60}m` : `${m}m`;
}
const clock = (ms: number) => new Date(ms).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', hour12: false });
const day = (ms: number) => `${new Date(ms).toLocaleDateString([], { weekday: 'short' })} ${clock(ms)}`;
const clock12 = (ms: number) => new Date(ms).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' }).toLowerCase();
const mins = (ms: number) => Math.max(1, Math.round(ms / 60000));

const WHY: Record<string, string> = {
  'no-token': 'No Claude sign-in found.', expired: 'Sign-in expired.', 'rate-limited': 'Rate limited.',
  network: "Couldn't reach Anthropic.", 'bad-response': 'Unexpected response from Anthropic.',
};

function limit(label: string, w: UsageWindow | null, when: (ms: number) => string) {
  return w ? `${label}: ${w.pct}% used${w.resetsAtMs ? `, resets ${when(w.resetsAtMs)}` : ''}` : '';
}

export function recentCodex(snap: Snapshot | null, now: number) {
  const u = snap?.codexUsage;
  return u && u.observedAtMs <= now && now - u.observedAtMs < 5 * 3600_000 ? u : null;
}

/** Codex limits only refresh while Codex runs: older than 10 min is stale. */
export const codexStale = (u: CodexUsage, now: number) => u.stale || now - u.observedAtMs > 600_000;

export function codexTip(u: CodexUsage, now: number) {
  return [
    limit('5-hour limit', u.fiveHour, clock) || '5-hour limit: N/A',
    limit('Weekly limit', u.sevenDay, day) || 'Weekly limit: N/A',
    `as of ${Math.floor((now - u.observedAtMs) / 60000)}m ago`,
  ].join('\n');
}

/** A window whose reset time has passed is back to 0% with no countdown until a fresh sample arrives. */
export const live = (w: UsageWindow | null, now: number): UsageWindow | null =>
  w && w.resetsAtMs != null && w.resetsAtMs <= now ? { pct: 0, precise: 0, resetsAtMs: null } : w;
const liveUsage = (u: UsageView, now: number): UsageView =>
  ({ ...u, fiveHour: live(u.fiveHour, now), sevenDay: live(u.sevenDay, now), fiveHourFullAtMs: u.fiveHour && live(u.fiveHour, now) !== u.fiveHour ? null : u.fiveHourFullAtMs });

export function meter(u: UsageView, now: number): Meter {
  u = liveUsage(u, now);
  const w = u.fiveHour;
  if (u.status === 'unavailable' || !w) {
    const ago = u.fetchedAtMs ? `Last updated ${mins(now - u.fetchedAtMs)} min ago.` : '';
    return {
      na: true, stale: false, age: '', pct: 0, level: '', reset: '', soon: '',
      line2: u.nextPollAtMs ? `retrying in ${mins(u.nextPollAtMs - now)} min` : u.fetchedAtMs ? `last updated ${mins(now - u.fetchedAtMs)} min ago` : '',
      tip: [WHY[u.reason ?? 'network'], ago].filter(Boolean).join(' '),
    };
  }
  const stale = u.status === 'stale' && u.fetchedAtMs ? `\nLast updated ${mins(now - u.fetchedAtMs)} min ago.` : '';
  const full = u.fiveHourFullAtMs != null && u.fiveHourFullAtMs > now ? u.fiveHourFullAtMs : null;
  // only worth saying when you'd run out before the window resets
  const runsOut = full && (!w.resetsAtMs || full < w.resetsAtMs) ? full : null;
  const pace = runsOut ? `\nAt your current rate you'll run out around ${clock12(runsOut)}${w.resetsAtMs ? `, before the reset at ${clock12(w.resetsAtMs)}` : ''}.` : '';
  return {
    na: false, stale: u.status === 'stale', age: u.status === 'stale' && u.fetchedAtMs ? fmtDuration(now - u.fetchedAtMs) : '', pct: w.pct, level: level(w.pct),
    reset: w.resetsAtMs ? fmtDuration(w.resetsAtMs - now) : '',
    soon: runsOut && runsOut - now <= 3600_000 ? fmtDuration(runsOut - now) : '',
    line2: '',
    tip: [limit('5-hour limit', w, clock), limit('Weekly limit', u.sevenDay, day)].filter(Boolean).join('\n') + pace + stale,
  };
}

export interface Lane { kind: 'claude' | 'codex'; pct: number | null; seven: number | null; level: '' | 'warn' | 'crit'; stale: boolean }
export interface MeterModel {
  lanes: Lane[];        // Claude first; Codex only when it ran in the last 5 h
  big: number | null;   // worst visible 5h value; null = unavailable (shown as "--")
  chip: string;         // reset countdown ("1h 12m"), only from 70% on; '' otherwise
  stale: boolean; tip: string;
}
export const chipTime = fmtDuration;

export function meterWindows(snap: Snapshot, now: number) {
  const claude = snap.usage.status === 'unavailable' ? null : live(snap.usage.fiveHour, now);
  const rc = recentCodex(snap, now);
  const codex = rc && { ...rc, fiveHour: live(rc.fiveHour, now), sevenDay: live(rc.sevenDay, now) };
  const cx = codex?.fiveHour ?? null;
  const driver = cx && (!claude || cx.pct > claude.pct) ? cx : claude;
  return { claude, codex, driver, reset: driver && driver.pct >= 70 ? driver.resetsAtMs : null };
}

export function meterModel(snap: Snapshot, now: number): MeterModel {
  const u = liveUsage(snap.usage, now), m = meter(u, now);
  const { claude, codex: cx, driver, reset } = meterWindows(snap, now);
  const lanes: Lane[] = [{ kind: 'claude', pct: claude?.pct ?? null, seven: m.na ? null : u.sevenDay?.pct ?? null, level: claude ? level(claude.pct) : '', stale: m.stale }];
  const cxStale = !!cx && codexStale(cx, now);
  if (cx) lanes.push({ kind: 'codex', pct: cx.fiveHour?.pct ?? null, seven: cx.sevenDay?.pct ?? null, level: cx.fiveHour ? level(cx.fiveHour.pct) : '', stale: cxStale });
  const row = (name: string, w: UsageWindow | null, when: (ms: number) => string) => w ? `${name}  ${w.pct}%${w.resetsAtMs ? `  resets ${when(w.resetsAtMs)}` : ''}` : '';
  const tip = [
    m.na ? m.tip : row('Claude 5h', claude, clock),
    !m.na && row('Claude 7d', u.sevenDay, day),
    m.stale && `Claude last updated ${m.age} ago`,
    cx && row('Codex 5h', cx.fiveHour, clock),
    cx && row('Codex 7d', cx.sevenDay, day),
    cx && cxStale && `Codex last updated ${fmtDuration(now - cx.observedAtMs)} ago`,
    meterLegend,
  ].filter(Boolean).join('\n');
  return {
    lanes, big: driver?.pct ?? null, stale: driver === claude ? m.stale : cxStale,
    chip: reset ? chipTime(reset - now) : '', tip,
  };
}
