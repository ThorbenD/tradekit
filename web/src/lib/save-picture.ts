// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/**
 * A picture kept on the reader's device. A download does it anywhere but on an iPhone or iPad,
 * where it ends in a file viewer, or in Files: only the share sheet, by its Save Image, puts one
 * among the photos. An Android phone's gallery shows its downloads.
 */
import { onApple } from './apple';
import { toast } from './toasts';

function download(blob: Blob, name: string): void {
  const url = URL.createObjectURL(blob);
  const link = document.createElement('a');
  link.href = url;
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
}

/** On the clipboard, or said why not. Safari only lets it begin in the press, with the picture still on its way. */
export function copyPicture(file: Promise<Blob | null>): void {
  const blob = file.then((b) => b ?? Promise.reject(new Error('No picture')));
  const failed = () => toast({ tone: 'warn', title: 'Not copied', body: 'This browser would not copy a picture: save it instead' });
  try {
    navigator.clipboard.write([new ClipboardItem({ 'image/png': blob })]).then(() => toast({ tone: 'info', title: 'Copied', body: 'The picture is on the clipboard' }, 4000), failed);
  } catch {
    failed();
  }
}

/** Best called at the press itself: a picture long in the making comes too late for the share sheet, and a notice asks for one more tap (`again`). */
export function savePicture(blob: Blob, name: string, again = false): void {
  // The file alone: with a title or a text beside it the sheet may leave Save Image out.
  const share = { files: [new File([blob], name, { type: blob.type })] };
  if (!onApple() || !navigator.canShare?.(share)) return download(blob, name);
  navigator.share(share).catch((e: unknown) => {
    const why = (e as Error | null)?.name;
    // Put away without saving, or still open from the press before.
    if (why === 'AbortError' || why === 'InvalidStateError') return;
    if (why !== 'NotAllowedError' || again) return download(blob, name);
    toast({ tone: 'info', title: 'The picture is ready', body: 'Tap here to save it.', action: () => savePicture(blob, name, true) }, 30_000);
  });
}
