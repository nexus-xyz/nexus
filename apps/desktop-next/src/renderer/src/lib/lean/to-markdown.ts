// Stands in for `mdast-util-to-markdown` and `markdown-table` in the page (vite.renderer.ts), 7 KB packed. They write
// Markdown, and `remark-gfm` brings them along with what reads it. The page only reads it.
export const defaultHandlers = {}
export const markdownTable = () => ''
