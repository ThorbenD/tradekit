import { assert, assertEquals } from 'jsr:@std/assert';
import { api } from '../lib/api.ts';
import type { WorkspaceDoc } from './model.ts';
import { activeDesktop, doc, localIsOurs, patchPanel, saveNow } from './store.ts';

Deno.test('a layout kept in this browser is only opened with when it is this browser’s', () => {
  assert(localIsOurs('abc123', 'abc123'), 'the copy this browser saved');
  assert(localIsOurs(null, 'abc123'), 'a copy from before the stamp existed is this browser’s own');
  assert(
    !localIsOurs('abc123', 'def456'),
    'pasting another browser’s id asks for their layout: opening with this one would save it over theirs',
  );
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
