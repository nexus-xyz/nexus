type Kind = 'image' | 'video' | 'audio' | 'embedded page' | 'output'

function filename(source: string) {
  const path = source.trim().split(/[?#]/, 1)[0]!
  // Never show credentials, inline bytes, or an opaque address as a file name.
  if (/^(?:https?:)?\/\//i.test(path)) {
    const url = path.startsWith('//') ? 'https:' + path : path
    return URL.canParse(url) ? new URL(url).pathname.split('/').at(-1)! : ''
  }
  if (/^[a-z][\w+.-]*:/i.test(path) && !path.startsWith('attachment:')) return ''
  return path.replace(/^attachment:/, '').split(/[/\\]/).at(-1)!
}

export function notShown(kind: Kind, source = '') {
  let name = filename(source)
  try {
    name = decodeURIComponent(name)
  } catch {
    // A literal percent sign is valid in a file name.
  }
  name = name.split(/[/\\]/).at(-1)!.replace(/[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]/gu, '').trim()
  const chars = Array.from(name)
  if (chars.length > 80) name = chars.slice(0, 59).join('') + '…' + chars.slice(-20).join('')
  return name ? `Couldn't show the ${kind} “${name}”.` : `Couldn't show this ${kind}.`
}
