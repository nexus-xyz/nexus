import { type LogFile, logFile } from './log-file'

// Whoever started the app may have closed its end of the output, as the older app does when it restarts into this one.
// Then a line is lost there, and not the app.
for (const out of [process.stdout, process.stderr]) out.on('error', () => {})

let file: LogFile | undefined

/** From here on the lines also go to `desktop.log` in `dir`. */
export function keepLog(dir: string) {
  file = logFile(dir)
}

/** Before the app ends or crashes: lines wait a moment, to be written together. */
export const flushLog = () => file?.flush()

/** Main's log. Never log a link, an address of a page or a title: they can carry what the person was doing. */
export const log = (level: 'info' | 'warn' | 'error', message: string) => {
  console[level](`[main] ${message}`)
  file?.add(`${new Date().toISOString()} ${level.toUpperCase()} ${message}`)
}
