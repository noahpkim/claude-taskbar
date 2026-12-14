// Pure HTML for the stats popover: plan limits, then local Claude activity.
import type { CodexUsage, Stats, UsageView, UsageWindow } from './contract';
import { level, meterLegend } from './usage';

export const compact = (n: number) => n >= 1e6 ? `${(n / 1e6).toFixed(1)}M` : n >= 1e3 ? `${(n / 1e3).toFixed(1)}k` : String(n);
const BAR_MAX = 20;

/** Local date of bar `i` of 7 (oldest first, today last). */
const dayOf = (s: Stats, i: number) => { const d = new Date(s.dayStartMs); d.setDate(d.getDate() - (6 - i)); return d; };
const weekday = (d: Date, style: 'short' | 'narrow') => d.toLocaleDateString([], { weekday: style });
export const resetLabel = (ms: number) => {
  const d = new Date(ms), h = d.getHours(), m = d.getMinutes();
  return `${weekday(d, 'short')} ${h % 12 || 12}${m ? ':' + String(m).padStart(2, '0') : ''} ${h < 12 ? 'am' : 'pm'}`; // fixed format, locale-independent
};

function limitRow(label: string, w: UsageWindow | null) {
  const reset = w?.resetsAtMs ? `resets ${resetLabel(w.resetsAtMs)}` : '';
  return `<div class="limit ${w ? level(w.pct) : ''}"><span>${label}</span><b>${w ? `${w.pct}%` : 'N/A'}</b>`
    + `<div class="bar">${w ? `<i style="width:${w.pct}%"></i>` : ''}</div><span>${reset}</span></div>`;
}

function provider(kind: 'claude' | 'codex', u: UsageView | CodexUsage | null | undefined, stale = false) {
  const claude = kind === 'claude';
  const hasUsage = u && (u.fiveHour || u.sevenDay);
  const age = hasUsage && stale && u.ageMs != null ? `updated ${Math.floor(u.ageMs / 60000)}m ago` : '';
  const rows = hasUsage
    ? limitRow('5-hour', u.fiveHour) + limitRow('Weekly', u.sevenDay)
    : `<div class="st">${claude ? 'Usage unavailable' : 'No Codex usage yet'}</div>`;
  return `<section><div class="hd"><b><i class="mk ${kind}"></i>${claude ? 'Claude' : 'GPT (Codex)'}</b><span class="st">${age}</span></div>${rows}</section>`;
}

export function statsHtml(s: Stats, usage?: UsageView, codex?: CodexUsage | null): string {
  const max = Math.max(1, ...s.daily);
  const bars = s.daily.map((v, i) => {
    const d = dayOf(s, i);
    return `<div class="dy"><i class="${i === s.daily.length - 1 ? 'pk' : ''}" style="height:${v ? Math.max(2, Math.round((v / max) * BAR_MAX)) : 2}px" title="${weekday(d, 'short')}: ${compact(v)} tokens"></i><span>${weekday(d, 'narrow')}</span></div>`;
  }).join('');
  const date = new Date(s.dayStartMs).toLocaleDateString([], { weekday: 'short', month: 'short', day: 'numeric' });
  return provider('claude', usage, usage?.status === 'stale') + provider('codex', codex, codex?.stale)
    + `<div class="st legend">${meterLegend}</div>`
    + `<div class="hd st"><span title="${date}">Claude today</span><span>${s.streakDays > 0 ? `${s.streakDays}-day streak` : ''}</span></div>`
    + `<div class="big"><div><b>${s.sessions}</b><span>sessions</span></div><div><b>${compact(s.tokens.total)}</b><span>tokens</span></div>`
    + `<div title="API-equivalent estimate, not your bill"><b>$${s.estCostUsd.toFixed(2)}</b><span>est. cost</span></div></div>`
    + `<div class="days" aria-label="Claude tokens per day">${bars}</div>`
    + `<div class="ft" title="API-equivalent estimate, not your bill"><span>7 days</span><span>${compact(s.weekTokens)} tokens</span><span>$${s.weekEstCostUsd.toFixed(2)} est.</span></div>`
    + (s.unpricedModels.length ? `<div class="hint">Cost excludes unpriced models: ${s.unpricedModels.join(', ').replaceAll('&', '&amp;').replaceAll('<', '&lt;')}</div>` : '');
}
