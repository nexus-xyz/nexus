import { expect, it } from 'vitest'
import { pictureIn } from './selfPicture'

it('takes a picture from a page, and nothing that only says it is one', () => {
  const said = (over: object) => pictureIn({ nexusFrame: 1, type: 'picture', ...over })
  expect(said({ src: 'data:image/webp;base64,UklGRg==' })).toBe('data:image/webp;base64,UklGRg==')
  expect(said({})).toBeNull()
  expect(said({ src: 'https://example.com/seen.png' })).toBeNull()
  expect(said({ src: 'data:image/svg+xml;base64,PHN2Zz4=' })).toBeNull()
  expect(said({ src: `data:image/webp;base64,${'A'.repeat(3_000_000)}` })).toBeNull()
  // A notice stands in place of the page. The first word of a page is no answer yet.
  expect(pictureIn({ nexusFrame: 1, type: 'notice' })).toBeNull()
  expect(pictureIn({ nexusFrame: 1, type: 'loaded' })).toBeUndefined()
  expect(pictureIn('picture')).toBeUndefined()
})
