import type { FilmNote, NoteTarget } from './notes'

const short = (text: string) => text.replace(/[\p{Cc}\p{Cf}\s]+/gu, ' ').trim().slice(0, 120)
const quoted = (text: string) => JSON.stringify(short(text))
const code = (text: string) => '`' + short(text).replaceAll('`', '′') + '`'
const plain = (text: string) => /^[\w./-]+$/.test(text) && text.length <= 120 ? text : quoted(text)

function time(frame: number, fps: number) {
  const tenths = Math.round(frame * 10 / fps)
  return Math.floor(tenths / 600) + ':' + ((tenths % 600) / 10).toFixed(1).padStart(4, '0')
}

export function noteTime({ from, to, fps }: NoteTarget) {
  if (!fps || fps <= 0) return null
  return time(from, fps) + (to === null ? '' : '–' + time(to, fps))
}

export function where(note: NoteTarget) {
  const { from, to } = note
  const frames = to === null ? `frame ${from}` : `frames ${from}–${to - 1}`
  const at = noteTime(note)
  return at ? at + ' (' + frames + ')' : frames
}

export function noteText(note: FilmNote, picture: string | null) {
  const { composition, element, area, version, scene } = note
  const title = [`On the video ${code(composition)} at ${where(note)}`]
  if (note.project) title.push('project ' + code(note.project))
  if (scene) title.push('scene ' + quoted(scene))
  if (version) title.push('version ' + version)
  const details: string[] = []
  if (element) {
    const at = element.source
    const component = at?.component ? ' in ' + code(at.component) : ''
    const source = at ? ', ' + plain(at.file) + ':' + at.line : ''
    details.push('Element: ' + quoted(element.text || element.selector) + component + source + '.')
  } else if (area) {
    const percent = (value: number) => Math.round(value * 1000) / 10 + '%'
    details.push(`Area: ${percent(area.x)} from left, ${percent(area.y)} from top, ${percent(area.width)} × ${percent(area.height)}.`)
  }
  if (picture) {
    const path = note.project ? note.project + '/' + picture : picture
    details.push('Picture: ' + (/^[\w./-]+$/.test(path) ? path : JSON.stringify(path)))
  }
  return title.join(', ') + ':' + (details.length ? '\n' + details.join(' ') : '') + '\n\n' + note.text
}
