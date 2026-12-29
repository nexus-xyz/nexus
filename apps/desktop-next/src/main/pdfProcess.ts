import { app, type WebContents } from 'electron'
import { PDF_FRAME } from '@shared/pdfFrame'

/**
 * The reader makes much that it needs once. V8 would rather let it lie: each of a reader's three heaps grew to 60 MB and
 * more of what nobody used. These keep the heaps near what is in use, for an index that takes a little longer.
 */
const SMALL_HEAPS = '--optimize-for-size --max-semi-space-size=2'

/**
 * Only the process of a PDF frame starts with small heaps. Chromium takes the switches from here as it starts a process,
 * and it starts one before it says where a new frame goes: the frame is known by its name (PDF_FRAME).
 */
export function smallPdfHeaps(contents: Pick<WebContents, 'on'>, line: Pick<typeof app.commandLine, 'appendSwitch' | 'removeSwitch'> = app.commandLine) {
  contents.on('frame-created', (_event, { frame }) => {
    if (frame?.name === PDF_FRAME) line.appendSwitch('js-flags', SMALL_HEAPS)
  })
  // By now its process starts, or has.
  contents.on('did-start-navigation', () => line.removeSwitch('js-flags'))
}
