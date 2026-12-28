import type { FileEntry } from '@shared/nexus-kit/protocol/types'

export interface Node {
  path: string
  name: string
  folder: boolean
  ignored: boolean
  children: Node[]
}

/** The tree of a flat list of files. A folder comes before a file, and both go by name. */
export function treeOf(entries: readonly FileEntry[]): Node[] {
  const root: Node = { path: '', name: '', folder: true, ignored: false, children: [] }
  const folders = new Map<string, Node>([['', root]])
  const folder = (path: string): Node => {
    const had = folders.get(path)
    if (had) return had
    const cut = path.lastIndexOf('/')
    const made: Node = { path, name: path.slice(cut + 1), folder: true, ignored: false, children: [] }
    folders.set(path, made)
    folder(path.slice(0, Math.max(cut, 0))).children.push(made)
    return made
  }
  for (const entry of entries) {
    if (entry.kind === 'folder') {
      folder(entry.path).ignored = !!entry.ignored
      continue
    }
    const cut = entry.path.lastIndexOf('/')
    folder(entry.path.slice(0, Math.max(cut, 0))).children.push({ path: entry.path, name: entry.path.slice(cut + 1), folder: false, ignored: !!entry.ignored, children: [] })
  }
  const sort = (node: Node) => {
    node.children.sort((a, b) => Number(b.folder) - Number(a.folder) || a.name.localeCompare(b.name))
    node.children.forEach(sort)
  }
  sort(root)
  return root.children
}

export interface Row {
  node: Node
  depth: number
  open: boolean
}

export function rowsOf(nodes: readonly Node[], expanded: Readonly<Record<string, boolean>>, depth = 0, rows: Row[] = []): Row[] {
  for (const node of nodes) {
    const open = node.folder && !!expanded[node.path]
    rows.push({ node, depth, open })
    if (open) rowsOf(node.children, expanded, depth + 1, rows)
  }
  return rows
}

/** The files a filter leaves, and the folders on the way to them. All of them are open. */
export function filteredRows(entries: readonly FileEntry[], query: string): Row[] {
  const needle = query.toLowerCase()
  // An ignored file is never found, and a folder shows for what is in it.
  const nodes = treeOf(entries.filter((entry) => entry.kind !== 'folder' && !entry.ignored && entry.path.toLowerCase().includes(needle)))
  const rows: Row[] = []
  const add = (node: Node, depth: number) => {
    rows.push({ node, depth, open: node.folder })
    node.children.forEach((child) => add(child, depth + 1))
  }
  nodes.forEach((node) => add(node, 0))
  return rows
}

/** The list with the files that git says were deleted: they keep their row. */
export function withDeleted(entries: readonly FileEntry[], status: ReadonlyMap<string, string> | undefined): readonly FileEntry[] {
  const gone = [...(status ?? [])].filter(([, what]) => what === 'deleted').map(([path]) => path)
  if (!gone.length) return entries
  const there = new Set(entries.map((entry) => entry.path))
  return [...entries, ...gone.filter((path) => !there.has(path)).map((path) => ({ path, kind: 'file' }) as FileEntry)]
}

/** The folders that hold something changed. */
export function changedFolders(status: ReadonlyMap<string, string> | undefined): ReadonlySet<string> {
  const folders = new Set<string>()
  for (const path of status?.keys() ?? []) for (let cut = path.lastIndexOf('/'); cut > 0; cut = path.lastIndexOf('/', cut - 1)) folders.add(path.slice(0, cut))
  return folders
}

/** Paths that hold the words, names first. Ignored files are never found. */
export function byName(entries: readonly FileEntry[], query: string, most = 500): { paths: string[]; total: number } {
  const needle = query.toLowerCase()
  const name: string[] = []
  const path: string[] = []
  for (const entry of entries) {
    if (entry.kind !== 'file' && entry.kind !== 'link') continue
    if (entry.ignored) continue
    const at = entry.path.toLowerCase()
    if (at.slice(at.lastIndexOf('/') + 1).includes(needle)) name.push(entry.path)
    else if (at.includes(needle)) path.push(entry.path)
  }
  return { paths: [...name, ...path].slice(0, most), total: name.length + path.length }
}

/** The files with nothing typed: those closed lately, newest first, then those that changed, then the rest. */
export function recentFirst(files: readonly string[], closed: readonly string[], changed: readonly string[]): { path: string; why: string }[] {
  const left = new Set(files)
  const take = (paths: readonly string[], why: string) => paths.filter((path) => left.delete(path)).map((path) => ({ path, why }))
  return [...take(closed, 'Recently closed'), ...take(changed, 'Changed'), ...take([...left], '')]
}
