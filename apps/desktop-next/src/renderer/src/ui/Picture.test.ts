import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { describe, expect, it } from 'vitest'
import { RemotePicture } from './Picture'

describe('a remote image waiting for consent', () => {
  it.each(['colab.research.google.com', 'trusted.'.repeat(20) + 'actual.example:8080', '123.example', 'xn--pple-43d.example'])('keeps the end of %s visible and the full host accessible', host => {
    const src = 'https://' + host + '/file.png'
    const html = renderToStaticMarkup(createElement(RemotePicture, { src, alt: 'Example' }))
    expect(html).toContain('aria-label="Load image from ' + host + '"')
    expect(html).toMatch(/<span[^>]*dir="rtl"[^>]*class="[^"]*truncate[^"]*"><bdi dir="ltr">/)
    expect(html).toContain('>' + host + '</bdi>')
    expect(html).not.toContain('<img')
  })
})
