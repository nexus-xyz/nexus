// The language of a file, by its name, as the highlighter and the editor call it.

const BY_EXTENSION: Record<string, string> = {
  rs: 'rust', ts: 'typescript', mts: 'typescript', cts: 'typescript', tsx: 'tsx', js: 'javascript', mjs: 'javascript', cjs: 'javascript', jsx: 'jsx', json: 'json',
  md: 'markdown', markdown: 'markdown', py: 'python', go: 'go', toml: 'toml', yaml: 'yaml', yml: 'yaml', css: 'css', html: 'html', htm: 'html', sh: 'bash', bash: 'bash', zsh: 'bash',
  sql: 'sql', c: 'c', h: 'c', cpp: 'cpp', cc: 'cpp', hpp: 'cpp', java: 'java', cs: 'csharp', rb: 'ruby', swift: 'swift', kt: 'kotlin', mk: 'make', svg: 'xml', xml: 'xml',
}

export function languageOf(path: string): string | undefined {
  const name = path.slice(path.lastIndexOf('/') + 1).toLowerCase()
  if (name === 'makefile') return 'make'
  if (name === 'dockerfile') return 'docker'
  const dot = name.lastIndexOf('.')
  return dot < 0 ? undefined : BY_EXTENSION[name.slice(dot + 1)]
}
