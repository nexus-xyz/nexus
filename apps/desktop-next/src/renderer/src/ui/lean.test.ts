import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it, vi } from 'vitest'

const merged: [string, string][] = []
vi.mock('tailwind-merge', async (original) => {
  const { extendTailwindMerge } = await original<{ extendTailwindMerge(options: object): (classes: string) => string }>()
  return {
    extendTailwindMerge(options: object) {
      const merge = extendTailwindMerge(options)
      return (classes: string) => {
        merged.push([classes, merge(classes)])
        return classes
      }
    },
  }
})
const { FileOpener, Markdown } = await import('./Markdown')

const EVERYTHING = `# One
## Two
### Three
#### Four
##### Five
###### Six

A **bold**, *slanted*, ~~gone~~ word, \`code\`, \`src/a.ts:3\`, [a link](https://example.com), <https://example.org>, https://example.net and a[^1] note.${'  '}
A new line.

![A picture](https://example.com/a.png)

- one
- two
  1. a
  2. b
     - deep

* [ ] to do
* [x] done

> A quote
>
> > in a quote

| Left | Right |
| :--- | ----: |
| a | **b** |

---

\`\`\`ts
const a = 1
\`\`\`

\`\`\`nolanguage
words
\`\`\`

\`\`\`
none
\`\`\`

<b>html</b>

[^1]: The note.
`

it('Streamdown never needs one class to win over another, so the page goes without tailwind-merge', () => {
  for (const streaming of [false, true])
    for (const opens of [null, () => {}])
      for (const text of [EVERYTHING, `${EVERYTHING}\n\nhalf a **wo`, `${EVERYTHING}\n\n| a | b |\n| - |`, `${EVERYTHING}\n\n\`\`\`ts\nconst`])
        renderToStaticMarkup(createElement(FileOpener, { value: opens }, createElement(Markdown, { text, streaming })))
  // The heading of the notes is for screen readers only: nobody sees how far it stands from the text.
  const seen = merged.filter(([given]) => !given.split(' ').includes('sr-only'))
  expect(merged.length).toBeGreaterThan(100)
  expect([...new Set(seen.filter(([given, made]) => given.trim().split(/\s+/).join(' ') !== made).map((pair) => pair.join(' → ')))]).toEqual([])
})
