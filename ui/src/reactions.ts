// One-shot reactions and the waiting timer. Pure.
import type { SessionView } from './contract';

export const REACT_MS = 2500;   // 20 frames at 8 fps
export const REACT_FRESH_MS = 10_000; // a reaction first seen older than this is history, not news

/** Which reaction to draw for a session now, or null. `seen` maps session id to the last atMs handled (mutated):
 *  a reaction already older than REACT_FRESH_MS at first sight (widget restart) never plays, and one plays only for its own 2.5 s. */
export function activeReaction(seen: Map<string, number>, id: string, r: SessionView['reaction'], now: number): 'commit' | 'push' | 'tests' | null {
  if (!r) return null;
  const first = !seen.has(id);
  seen.set(id, r.atMs);
  if (first && now - r.atMs > REACT_FRESH_MS) return null;
  const age = now - r.atMs;
  return age > -2000 && age < REACT_MS ? r.kind : null; // small negative = clock skew
}

/** Minutes label for an amber Pip: hidden under a minute, "1m".."59m", then "1h+". */
export function waitLabel(sinceMs: number | null, now: number): string {
  if (sinceMs == null) return '';
  const m = Math.floor((now - sinceMs) / 60000);
  return m < 1 ? '' : m >= 60 ? '1h+' : `${m}m`;
}
