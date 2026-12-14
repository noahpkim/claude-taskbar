// Pure HTML for the stats popover: Claude and Codex limits side by side, then one line of today's activity.
import type { CodexUsage, Stats, UsageView, UsageWindow } from './contract';
import { level } from './usage';

export const compact = (n: number) => n >= 1e6 ? `${(n / 1e6).toFixed(1)}M` : n >= 1e3 ? `${(n / 1e3).toFixed(1)}k` : String(n);

const weekday = (d: Date, style: 'short' | 'narrow') => d.toLocaleDateString([], { weekday: style });
export const resetLabel = (ms: number) => {
  const d = new Date(ms), h = d.getHours(), m = d.getMinutes();
  return `${weekday(d, 'short')} ${h % 12 || 12}${m ? ':' + String(m).padStart(2, '0') : ''} ${h < 12 ? 'am' : 'pm'}`; // fixed format, locale-independent
};

const clock = (ms: number) => {
  const d = new Date(ms);
  return d.toDateString() === new Date().toDateString() ? resetLabel(ms).replace(/^\S+ /, '') : resetLabel(ms);
};

function provider(kind: 'claude' | 'codex', u: UsageView | CodexUsage | null | undefined, stale = false) {
  const name = `<span class="nm">${kind === 'claude' ? 'Claude' : 'Codex'}</span>`;
  const five = u?.fiveHour, week = u?.sevenDay;
  if (!five && !week) return `<section class="pv">${name}<div class="st">${kind === 'claude' ? 'Usage unavailable' : 'No Codex usage yet'}</div></section>`;
  const when = stale && u?.ageMs != null ? `updated ${Math.floor(u.ageMs / 60000)}m ago` : five?.resetsAtMs ? `resets ${clock(five.resetsAtMs)}` : '';
  const wk = week ? `<span class="${level(week.pct)}" title="${week.resetsAtMs ? `Weekly limit resets ${resetLabel(week.resetsAtMs)}` : 'Weekly limit'}">week ${week.pct}%</span>` : '';
  return `<section class="pv p-${kind} ${five ? level(five.pct) : ''}"><div class="hd">${name}<b>${five ? `${five.pct}%` : '--'}</b></div>`
    + `<div class="bar"><i style="width:${five?.pct ?? 0}%"></i></div><div class="hd st"><span>${when}</span>${wk}</div></section>`;
}

export function statsHtml(s: Stats, usage?: UsageView, codex?: CodexUsage | null): string {
  const cost = `API-equivalent estimate, not your bill${s.unpricedModels.length ? `; excludes ${s.unpricedModels.join(', ').replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('"', '&quot;')}` : ''}`;
  return provider('claude', usage, usage?.status === 'stale') + provider('codex', codex, codex?.stale)
    + `<div class="hd st today"><span>Claude today</span><span><span title="${compact(s.tokens.total)} tokens">${s.sessions} sessions</span> · <span title="${cost}">$${s.estCostUsd.toFixed(2)} est.</span></span></div>`;
}
