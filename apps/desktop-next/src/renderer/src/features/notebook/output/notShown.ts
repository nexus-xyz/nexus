type Kind = 'image' | 'video' | 'audio' | 'embedded page' | 'output'

/** The file name that a URL asks for, decoded. An output names its media by URL. */
export function sourceName(source: string) {
  const path = source.trim().split(/[?#]/, 1)[0]!
  // Never show credentials, inline bytes, or an opaque address as a file name.
  if (/^(?:https?:)?\/\//i.test(path)) {
    const url = path.startsWith('//') ? 'https:' + path : path
    return URL.canParse(url) ? decoded(new URL(url).pathname.split('/').at(-1)!) : ''
  }
  if (/^[a-z][\w+.-]*:/i.test(path) && !path.startsWith('attachment:')) return ''
  return decoded(path.replace(/^attachment:/, '').split(/[/\\]/).at(-1)!)
}

function decoded(name: string) {
  try {
    return decodeURIComponent(name)
  } catch {
    // A literal percent sign is valid in a file name.
    return name
  }
}

/** Hostile words for one line: no control or direction characters, and the middle of a long one cut out. */
export function clean(text: string, max = 80) {
  text = text.replace(/[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]/gu, '').trim()
  const chars = Array.from(text)
  return chars.length > max ? chars.slice(0, max - 21).join('') + '…' + chars.slice(-20).join('') : text
}

/** `name` is a file or attachment name that is already decoded. It is never read as a URL. */
export function notShown(kind: Kind, name = '') {
  name = clean(name.split(/[/\\]/).at(-1)!)
  return name ? `Couldn't show the ${kind} “${name}”.` : `Couldn't show this ${kind}.`
}
