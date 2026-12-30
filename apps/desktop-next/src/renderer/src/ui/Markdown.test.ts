import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import { Markdown } from './Markdown'

const draw = (props: Parameters<typeof Markdown>[0]) => renderToStaticMarkup(createElement(Markdown, props))

// Chat and Markdown files leave `whole` out: an answer that is still coming gets its marks closed.
it.each([true, false])('closes a half-written mark and hides a half-written tag, streaming: %s', (streaming) => {
  const html = draw({ text: 'It is **almost <span', streaming })
  expect(html).toContain('data-streamdown="strong"')
  expect(html).not.toContain('**')
  expect(html).not.toContain('&lt;span')
})

it('draws a whole text as written', () => {
  const html = draw({ text: 'It is **almost <span', whole: true })
  expect(html).toContain('**almost &lt;span')
})
