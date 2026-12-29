import { assert, assertEquals } from 'jsr:@std/assert';
import { api } from '../lib/api.ts';
import { identity } from '../lib/owner.ts';
import { readPref, writePref } from '../lib/prefs.ts';
import { defaultWorkspace, type WorkspaceDoc } from './model.ts';
import { activeDesktop, doc, localIsOurs, patchPanel, saveNow } from './store.ts';

Deno.test('a layout kept in this browser is only opened with when it is this browser’s', () => {
  assert(localIsOurs('abc123', 'abc123'), 'the copy this browser saved');
  assert(localIsOurs(null, 'abc123'), 'a copy from before the stamp existed is this browser’s own');
  assert(
    !localIsOurs('abc123', 'def456'),
    'pasting another browser’s id asks for their layout: opening with this one would save it over theirs',
  );
});

Deno.test('an edit before the first sync after reload merges the 409 against the persisted server copy', async (t) => {
  const initial = defaultWorkspace();
  const chartOf = (copy: WorkspaceDoc) => Object.values(copy.panels).find((p) => p.type === 'chart')!;
  const id = chartOf(initial).id;
  const checkpointKeys = ['workspace', 'workspace-owner', 'workspace-base'];
  const prefs = checkpointKeys.map((key) => readPref(key));
  const originalGet = api.workspace;
  const originalPut = api.saveWorkspace;
  const initialGet = Promise.withResolvers<Awaited<ReturnType<typeof api.workspace>>>();
  const remote = structuredClone(initial);
  chartOf(remote).studies = 'oi:33023,vpvr';
  remote.savedAt = remote.desktops[0]!.savedAt = 20;
  let version = 8;
  let saved: WorkspaceDoc | undefined;
  const requests: number[] = [];
  try {
    writePref('workspace', JSON.stringify(initial));
    writePref('workspace-owner', identity());
    writePref('workspace-base', '');
    api.workspace = () => Promise.resolve({ id: 'default', version: 7, doc: structuredClone(initial) });
    const first = await import('./store.ts?before-reload');
    await first.syncWithServer();

    api.workspace = () => initialGet.promise;
    api.saveWorkspace = (_id, body) => {
      requests.push(body.version);
      if (body.version !== version) return Promise.resolve({ version, conflict: true, doc: structuredClone(remote) });
      saved = structuredClone(body.doc as WorkspaceDoc);
      return Promise.resolve({ version: ++version, conflict: false });
    };
    const reloaded = await import('./store.ts?after-reload');
    const syncing = reloaded.syncWithServer();
    reloaded.patchPanel(id, { timeframe: '15m' });
    reloaded.saveNow();
    await new Promise((resolve) => setTimeout(resolve, 0));
    const savedBeforeGet = saved;
    initialGet.resolve({ id: 'default', version: 8, doc: remote });
    await syncing;

    assert(savedBeforeGet);
    assertEquals(chartOf(savedBeforeGet).studies, 'oi:33023,vpvr');
    assert(saved);
    assertEquals(chartOf(saved).studies, 'oi:33023,vpvr');
    assertEquals(chartOf(saved).timeframe, '15m');
    assertEquals(chartOf(reloaded.doc).studies, 'oi:33023,vpvr');
    assertEquals(requests, [7, 8]);

    await t.step('a newer storage event preserves this tab’s independent study edit', async () => {
      const tab = structuredClone(saved!);
      chartOf(tab).timeframe = '30m';
      tab.savedAt = tab.desktops[0]!.savedAt = Date.now() + 100;
      reloaded.patchPanel(id, { studies: 'oi:33023,vpvr,ema:50' });
      dispatchEvent(Object.assign(new Event('storage'), { key: 'tradoor:workspace', newValue: JSON.stringify(tab) }));
      await new Promise((resolve) => setTimeout(resolve, 0));
      reloaded.saveNow();
      await new Promise((resolve) => setTimeout(resolve, 0));
      assertEquals(chartOf(reloaded.doc).studies, 'oi:33023,vpvr,ema:50');
      assertEquals(chartOf(reloaded.doc).timeframe, '15m');
      assertEquals(reloaded.doc.savedAt, tab.savedAt);
    });
  } finally {
    api.workspace = originalGet;
    api.saveWorkspace = originalPut;
    for (const [i, key] of checkpointKeys.entries()) {
      const value = prefs[i];
      if (value == null) localStorage.removeItem(`tradoor:${key}`);
      else writePref(key, value);
    }
  }
});

Deno.test('a save in flight keeps the version snapshot used to merge the next edit', async () => {
  const chart = Object.values(doc.panels).find((p) => p.type === 'chart')!;
  const desk = activeDesktop();
  const panel = (copy: WorkspaceDoc) => copy.desktops.find((d) => d.id === desk)!.panels![chart.id]!;
  const release = Promise.withResolvers<void>();
  const original = api.saveWorkspace;
  let server: WorkspaceDoc;
  let saved: WorkspaceDoc | undefined;
  api.saveWorkspace = async (_id, body) => {
    if (body.version === 0) {
      server = structuredClone(body.doc as WorkspaceDoc);
      await release.promise;
      return { version: 1, conflict: false };
    }
    if (body.version === 1) {
      panel(server).timeframe = '1h';
      server.desktops.find((d) => d.id === desk)!.savedAt += 10;
      return { version: 2, conflict: true, doc: server };
    }
    saved = structuredClone(body.doc as WorkspaceDoc);
    return { version: 3, conflict: false };
  };
  try {
    patchPanel(chart.id, { studies: 'rsi:14' });
    saveNow();
    patchPanel(chart.id, { studies: 'oi:33023,vpvr,rsi:14' });
    saveNow();
    release.resolve();
    await new Promise((resolve) => setTimeout(resolve, 0));
    const stored = saved && panel(saved);
    assert(stored?.type === 'chart');
    assertEquals(stored.studies, 'oi:33023,vpvr,rsi:14');
  } finally {
    api.saveWorkspace = original;
  }
});
