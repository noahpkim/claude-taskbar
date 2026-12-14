// Pure HTML for the hover card.
import type { AgentState, SessionView, Stats, SubagentView } from './contract';

export type SessionSpend = Stats['bySession'][string];
import { ACCESSORIES, accessoriesShown, sharedAccessory } from './layout';
import { spritePx, miniSprite, pipSprite } from './render';
import { fmtDuration } from './usage';

const esc = (s: string) => s.replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]!);
const LABEL: Record<AgentState, string> = {
  typing: 'typing', searching: 'searching', running: 'running', thinking: 'thinking', 'needs-permission': 'needs you',
  done: 'done', asleep: 'asleep', stale: 'no signal', error: 'error',
};
const mmss = (ms: number) => { const s = Math.max(0, Math.floor(ms / 1000)); return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`; };
const toolLine = (t: { name: string; target: string | null } | null) => (t ? `${t.name}${t.target ? ' ' + t.target : ''}` : '');

const TYPE_NAMES: Record<string, string> = { 'general-purpose': 'Agent', explore: 'Explore', plan: 'Plan' };

/** Row text: the spawn description when present, else a readable type name. */
export function subagentName(a: Pick<SubagentView, 'type' | 'label'>): string {
  if (a.type.startsWith('gpt')) {
    const name = a.type.startsWith('gpt:') ? a.type.slice(4).trim() : '';
    return name ? `Codex · ${name}` : 'Codex';
  }
  if (a.label?.trim()) return a.label.trim();
  const known = TYPE_NAMES[a.type.toLowerCase()];
  return known ?? a.type.replace(/[-_]+/g, ' ').split(' ').map(w => w.charAt(0).toUpperCase() + w.slice(1)).join(' ');
}

/** Names for a list of rows; rows whose text would be identical get " 1", " 2", ... */
export function subagentNames(list: Pick<SubagentView, 'type' | 'label'>[]): string[] {
  const base = list.map(subagentName), seen: Record<string, number> = {};
  return base.map(n => (base.filter(x => x === n).length > 1 ? `${n} ${(seen[n] = (seen[n] ?? 0) + 1)}` : n));
}

/** Small flame beside the title; only the single hottest session gets one. */
export function flameIcon(s: SessionView, dpr: number): string {
  return s.burnHot ? `<i class="fi" title="Using the most of the last hour" style="--px:${spritePx(8, dpr)}px;--h:${spritePx(9, dpr)}px;background-image:url(sprites/flame-icon.png)"></i>` : '';
}

export const SUB_ROWS = 4;

/** "+N" list card: one clickable row per hidden session, the ones that need you first. */
export function listHtml(sessions: SessionView[], dpr: number): string {
  const rank = (s: SessionView) => (s.state === 'needs-permission' || s.childNeedsYou ? 0 : 1);
  return [...sessions].sort((a, b) => rank(a) - rank(b)).map(s => {
    const need = rank(s) === 0, label = s.state !== 'needs-permission' && s.childNeedsYou ? 'subagent needs you' : LABEL[s.state];
    return `<button class="li" data-id="${esc(s.id)}">${pipSprite(s.state, 24, dpr, s.source)}<span class="project">${esc(s.project)}</span><span class="st${need ? ' need' : ''}">${label}</span></button>`;
  }).join('');
}

export function cardHtml(s: SessionView, now: number, dpr: number, spend?: SessionSpend, all: SessionView[] = [s]): string {
  const { source } = s;
  const need = s.state === 'needs-permission';
  const live = !['asleep', 'done', 'stale'].includes(s.state);
  const tool = need && s.pending ? toolLine({ name: s.pending.toolName ?? '', target: s.pending.target }) : toolLine(s.tool);
  const meta = s.adopted ? ['started before widget']
    : [fmtDuration(now - (live ? s.turnStartedAtMs ?? s.startedAtMs : s.startedAtMs)), s.contextPct != null ? `context ${s.contextPct}%` : '', spend ? `$${spend.estCostUsd.toFixed(2)}` : ''].filter(Boolean);
  const shown = s.subagents.slice(0, SUB_ROWS), more = s.subagents.length - shown.length;
  const names = subagentNames(shown);
  const subs = shown.map((a, i) => `${miniSprite(a, source, dpr)}<span class="t" title="${esc(names[i])}">${esc(names[i])}</span><span class="e">${a.state === 'needs-permission' ? '<b class="need">needs you</b> ' : ''}${mmss(now - a.startedAtMs)}</span>`).join('')
    + (more > 0 ? `<span class="more">+${more} more</span>` : '');
  return `<div class="hd"><b>${source !== 'codex' && accessoriesShown() ? `<i class="ai" style="--px:${spritePx(12, dpr)}px;background-image:url(sprites/acc/icon-${ACCESSORIES[sharedAccessory(all, s.project)]}.png)"></i>` : ''}<span class="project">${esc(s.project)}</span>${source === 'codex' ? '<small class="codex">Codex</small>' : ''}${flameIcon(s, dpr)}</b><span class="st${need ? ' need' : ''}">${LABEL[s.state]}</span></div>`
    + (tool ? `<div class="tool" title="${esc(tool)}">${esc(tool)}</div>` : '')
    + `<div class="meta"${spend ? ' title="API-equivalent estimate, not your bill"' : ''}>${meta.join(' · ')}</div>`
    + (subs ? `<div class="sub">${subs}</div>` : '')
    + (need ? '<div class="hint">Click to answer</div>' : '');
}
