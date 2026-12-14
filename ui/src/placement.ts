import type { Dock, Monitor, Placement, Settings } from './contract';

// Only reverse the two strip groups, keeping the Pips in stable order.
export const dockLayout = (dock?: Dock) => ({
  direction: dock?.side === 'right' ? 'row-reverse' : 'row',
  floating: dock?.side === 'float',
});

const esc = (s: string) => s.replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]!);
const LABEL: Record<Placement, string> = { auto: 'Auto', left: 'Left', right: 'Right' };

/** "Widget position": the side is always offered; the monitor choice only when there is more than one display. */
export function positionHtml(s: Settings, monitors: Monitor[]): string {
  const cur = s.placement ?? 'auto';
  const seg = (['auto', 'left', 'right'] as Placement[]).map(p => `<label class="seg"><input type="radio" name="placement" id="pos-${p}" value="${p}"${p === cur ? ' checked' : ''}>${LABEL[p]}</label>`).join('');
  const mon = monitors.length > 1
    ? `<div class="r tall"><label class="grow" for="monitor">Monitor</label><select id="monitor"><option value="">Primary</option>${monitors.filter(m => !m.primary).map(m => `<option value="${esc(m.id)}"${s.monitor === m.id ? ' selected' : ''}>${esc(m.label)}</option>`).join('')}</select></div>`
    : '';
  return `<section><h2>Widget position</h2><div class="card"><div class="r tall"><span class="grow" id="posLabel">Position</span><span class="segs" role="radiogroup" aria-labelledby="posLabel">${seg}</span></div>${mon}</div></section>`;
}
