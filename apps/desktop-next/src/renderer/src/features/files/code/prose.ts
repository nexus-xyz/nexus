// The Markdown of a language server as plain nodes: its code, and its words. Nothing of it becomes HTML or a link.

export function proseOf(markdown: string): HTMLElement {
  const box = document.createElement('div')
  box.className = 'selectable flex flex-col gap-1.5 font-sans text-sm'
  const parts = markdown.replaceAll('\r\n', '\n').split(/^```.*$/m)
  parts.forEach((part, at) => {
    const text = part.replace(/^\n+|\s+$/g, '')
    if (!text) return
    if (at % 2) {
      const code = document.createElement('pre')
      code.className = 'whitespace-pre-wrap font-mono text-xs text-foreground'
      code.textContent = text
      return box.append(code)
    }
    for (const words of text.split(/\n{2,}|^---+$/m)) {
      const line = document.createElement('p')
      line.className = 'whitespace-pre-wrap text-muted-foreground'
      // `code` keeps its look; the other signs go.
      words.trim().split(/`([^`\n]+)`/).forEach((piece, i) => {
        const node = document.createElement(i % 2 ? 'code' : 'span')
        if (i % 2) node.className = 'font-mono text-xs text-foreground'
        node.textContent = i % 2 ? piece : piece.replace(/^#+ /gm, '').replace(/\*\*|__/g, '').replace(/!?\[([^\]]*)\]\([^)]*\)/g, '$1').replace(/\\([\\`*_{}[\]()#+.!<>-])/g, '$1')
        if (node.textContent) line.append(node)
      })
      if (line.textContent) box.append(line)
    }
  })
  return box
}
