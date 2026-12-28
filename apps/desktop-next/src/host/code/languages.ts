import { readdir, stat } from 'node:fs/promises'
import { dirname, extname, join } from 'node:path'
import { isInside } from './place'

// Which language server a file goes to, and the project it belongs to (GPUI language_server/config.rs).

export type ServerKind = 'rust' | 'clangd' | 'typescript' | 'python' | 'java' | 'go' | 'csharp'

export const SERVERS: Record<ServerKind, { program: string; args: string[]; settings?: object }> = {
  // Reads the source only: a project's build scripts and macros would run its code.
  rust: { program: 'rust-analyzer', args: [], settings: { cargo: { buildScripts: { enable: false } }, procMacro: { enable: false }, checkOnSave: false } },
  clangd: { program: 'clangd', args: [] },
  typescript: { program: 'typescript-language-server', args: ['--stdio'] },
  python: { program: 'pylsp', args: [] },
  java: { program: 'jdtls', args: [] },
  go: { program: 'gopls', args: ['serve'] },
  csharp: { program: 'csharp-ls', args: [] },
}

const LANGUAGES: [ServerKind, string, string][] = [
  ['rust', 'rust', 'rs'],
  ['clangd', 'c', 'c h'],
  ['clangd', 'cpp', 'cc cpp cxx hh hpp hxx'],
  ['typescript', 'javascript', 'js mjs cjs'],
  ['typescript', 'javascriptreact', 'jsx'],
  ['typescript', 'typescript', 'ts mts cts'],
  ['typescript', 'typescriptreact', 'tsx'],
  ['python', 'python', 'py pyi pyw'],
  ['java', 'java', 'java'],
  ['go', 'go', 'go'],
  ['csharp', 'csharp', 'cs'],
]

export function languageOf(file: string): { kind: ServerKind; language: string } | undefined {
  const end = extname(file).slice(1)
  if (end === 'C' || end === 'H') return { kind: 'clangd', language: 'cpp' }
  const found = LANGUAGES.find(([, , ends]) => end && ends.split(' ').includes(end.toLowerCase()))
  return found && { kind: found[0], language: found[1] }
}

/** Looked for in turn, each from the file's folder up to `scope`. A name that starts with `*` is an ending. */
const MARKERS: Record<ServerKind, string[][]> = {
  rust: [['Cargo.toml', 'rust-project.json']],
  clangd: [['compile_commands.json', 'compile_flags.txt', '.clangd']],
  typescript: [['tsconfig.json', 'jsconfig.json', 'package.json']],
  python: [['pyproject.toml', 'setup.py', 'setup.cfg', 'requirements.txt', 'Pipfile']],
  java: [['settings.gradle', 'settings.gradle.kts'], ['pom.xml', 'build.gradle', 'build.gradle.kts', '.project']],
  go: [['go.work'], ['go.mod']],
  csharp: [['*.sln', '*.slnx'], ['*.csproj']],
}

/** The project's folder. Undefined: a Rust or C# file of no project, which its server does nothing with. */
export async function projectOf(kind: ServerKind, scope: string, file: string): Promise<string | undefined> {
  const folders: string[] = []
  for (let at = dirname(file); at === scope || isInside(scope, at); at = dirname(at)) {
    folders.push(at)
    if (at === scope) break
  }
  for (const names of MARKERS[kind])
    for (const folder of folders) if (await holds(folder, names)) return folder
  return kind === 'rust' || kind === 'csharp' ? undefined : scope
}

async function holds(folder: string, names: string[]): Promise<boolean> {
  const listed = names.some((name) => name.startsWith('*')) ? await readdir(folder).catch(() => []) : []
  for (const name of names) {
    const found = name.startsWith('*') ? listed.find((one) => one.toLowerCase().endsWith(name.slice(1))) : name
    if (found && (await stat(join(folder, found)).then((one) => one.isFile(), () => false))) return true
  }
  return false
}
