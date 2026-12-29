import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { describe, expect, it } from 'vitest'
import { Replies } from './Replies'

describe('a reply in the composer', () => {
  it('gives the whole quote and reply as tooltips, so a cut one can still be read', () => {
    const quote = 'The redirect lost its next parameter because login.ts read it after the session was made.'
    const text = 'Yes, keep the redirect target and add a test that an address outside the site is refused every time.'
    const html = renderToStaticMarkup(createElement(Replies, { draft: 's', replies: [{ id: 'r', quote, text }] }))
    expect(html).toContain(`title="${quote}"`)
    expect(html).toContain(`title="${text}"`)
  })
})
