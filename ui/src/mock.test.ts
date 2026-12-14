import { mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, expect, it, vi } from 'vitest';
import type { Snapshot } from './contract';
import { installMock } from './mock';
import { recentCodex } from './usage';

vi.mock('@tauri-apps/api/mocks', () => ({ mockIPC: vi.fn() }));
afterEach(() => vi.unstubAllGlobals());

async function snapshot(search: string) {
  vi.stubGlobal('location', { search });
  vi.stubGlobal('document', { body: { style: {} } });
  await installMock();
  return vi.mocked(mockIPC).mock.lastCall![0]('get_snapshot') as Snapshot;
}

it('assigns source by session position and exposes recent Codex usage', async () => {
  const snap = await snapshot('?mock&states=typing,searching,thinking,done&src=claude,codex,unknown&cx=31&usage=unavailable');
  expect(snap.sessions.map(s => s.source)).toEqual(['claude', 'codex', 'claude', 'claude']);
  expect(recentCodex(snap, Date.now())?.fiveHour?.pct).toBe(31);
});

it('accepts zero Codex usage and applies source to the default fixture session', async () => {
  const snap = await snapshot('?mock&src=codex,claude&cx=0');
  expect(snap.sessions.map(s => s.source)).toEqual(['codex']);
  expect(snap.codexUsage?.fiveHour?.pct).toBe(0);
});

it.each(['', '&cx=', '&cx=%20', '&cx=invalid', '&cx=Infinity'])('preserves the default snapshot for %s', async (query) => {
  const snap = await snapshot(`?mock${query}`);
  expect(snap.sessions.map(s => s.source)).toEqual(['claude']);
  expect(snap.codexUsage).toBeNull();
});
