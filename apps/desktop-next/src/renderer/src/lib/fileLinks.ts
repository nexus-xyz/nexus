// The files that the links of an answer name. The rules are the desktop app's (nexus-workbench inline_media
// `file_reference`): a path on the computer, never a web address, with an optional `#L12` or `:12`.

export interface FileLink {
  path: string
  line?: number
}

// eslint-disable-next-line no-control-regex
const CONTROL = /[\u0000-\u001f\u007f]/

export function fileReference(raw: string): FileLink | undefined {
  let path = raw.trim()
  if (!path || CONTROL.test(path) || path.startsWith('#') || path.startsWith('//') || path.startsWith('\\\\')) return
  const url = /^file:(?:\/\/(?:localhost)?)?(?=\/)/i.exec(path)
  if (url) path = path.slice(url[0].length)
  else if (/^file:/i.test(path)) return
  else if (path.startsWith('sandbox:/')) path = path.slice('sandbox:'.length)
  // `main.rs:12` reads like a scheme.
  else if (/^[a-z][\w+.-]*:/i.test(path) && !/^[a-z]:[\\/]/i.test(path) && (path.includes('://') || !/\.\w+:\d+(?::\d+)?$/.test(path))) return
  if (/^\d{1,3}(?:\.\d{1,3}){3}(?::|\/|$)/.test(path)) return
  const at = /(?:#L(\d+)(?:-L?\d+)?|:(\d+)(?::\d+)?)$/.exec(path)
  if (at) path = path.slice(0, at.index)
  try {
    path = decodeURIComponent(path)
  } catch {
    return
  }
  path = path.replace(/\\/g, '/').replace(/^(?:\.\/)+/, '')
  if (!path || path.startsWith('//') || CONTROL.test(path) || path.includes('?')) return
  const line = Number(at?.[1] ?? at?.[2])
  return { path, line: line || undefined }
}

/** The person's words with the files that they name with "@" on their own: `@src/app.ts`, `@"my notes.md"`. */
export function mentions(text: string): (string | { text: string; file: FileLink })[] {
  const parts: (string | { text: string; file: FileLink })[] = []
  let last = 0
  for (const match of text.matchAll(/(?<=^|[\s(])@(?:"([^"\n]+)"|([\p{L}\p{N}_./+-]*[\p{L}\p{N}_]))/gu)) {
    const path = match[1] ?? match[2]!
    // A session's name or a person has no ending and no folder. A folder has no page in Files.
    if (!/\.\w+$/.test(path) || path.includes('//')) continue
    if (match.index > last) parts.push(text.slice(last, match.index))
    parts.push({ text: match[0], file: { path: path.replace(/^(?:\.\/)+/, '') } })
    last = match.index + match[0].length
  }
  if (last < text.length) parts.push(text.slice(last))
  return parts
}

const CODE = /^ {0,3}(`{3,}|~{3,})[^\n]*\n[\s\S]*?(?:^ {0,3}\1[`~]*[ \t]*$|$(?![\s\S]))|(`+)(?:(?!\2)[\s\S])+?\2/gm
const LINK = /\[(?:[^\][]|\[[^\][]*\])*\]\(\s*(?:<([^<>\n]*)>|((?:[^\s()]|\([^\s()]*\))+))(?:\s+["'(][^\n)]*)?\s*\)/g

/** The files that Markdown links to, outside its code. */
export const fileLinks = (markdown: string): FileLink[] => [...markdown.replace(CODE, ' ').matchAll(LINK)].flatMap((match) => fileReference(match[1] ?? match[2]!) ?? [])

// A code span names a file only when it reads as a path, so `self.files` or `foo.bar()` stays code (nexus-workbench
// file_refs `code_reference`).
const KNOWN = new Set(
  ('rs ts tsx js jsx mjs cjs py rb go java kt kts swift c h cc cpp hpp cs m mm php lua dart ex exs erl zig nix scala hs ml elm vue svelte sql sh bash zsh fish ps1 proto graphql gql tf hcl gradle ipynb wasm ' +
    'md mdx markdown txt json jsonc toml yaml yml lock ini cfg conf env log xml csv tsv html htm css scss less patch diff ' +
    'png jpg jpeg gif webp avif svg pdf mp4 webm mov doc docx odt rtf xls xlsx ods ppt pptx odp').split(' '),
)
const COMMAND = /^(?:npm|pnpm|yarn|git|cargo|python|node|cd|cat|open) /

export function codeReference(text: string): FileLink | undefined {
  const link = fileReference(text)
  const extension = link && /[^/]\.([A-Za-z0-9]+)$/.exec(link.path)?.[1]?.toLowerCase()
  if (!link || !extension || /[<>|`*;=(){}$&]/.test(link.path) || COMMAND.test(link.path)) return
  if (/\s/.test(link.path) && !/^(?:\/|~|\.\.?\/)/.test(link.path)) return
  if (!link.path.includes('/') && !KNOWN.has(extension)) return
  return link
}
