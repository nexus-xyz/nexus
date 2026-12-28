import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it, vi } from 'vitest'
import { CodeBlock } from './CodeBlock'
import { highlighter } from './highlighter'

/** Answers each block with one red line for each of its lines. */
class FakeWorker {
  onmessage?: (event: { data: unknown }) => void
  postMessage({ id, code }: { id: number; code: string }) {
    this.onmessage?.({ data: { id, tokens: code.split('\n').map((content) => [{ content, htmlStyle: { color: '#f00', '--shiki-dark': '#0f0' } }]) } })
  }
}

it('draws a block that was coloured before with its colours at once', () => {
  vi.stubGlobal('Worker', FakeWorker)
  const draw = () => renderToStaticMarkup(createElement(CodeBlock, { code: 'a\n\nb\n', language: 'ts', isIncomplete: false }))
  const ask = (isIncomplete: boolean) => highlighter.highlight({ code: 'a\n\nb', language: 'ts', isIncomplete, themes: ['github-light', 'github-dark'] }, () => {})
  expect(draw()).not.toContain('--sdm-c')
  // Half a block is not kept.
  ask(true)
  expect(draw()).not.toContain('--sdm-c')
  ask(false)
  expect(draw()).toContain('--sdm-c:#f00;--shiki-dark:#0f0')
  // Each line keeps its place, an empty one too.
  expect(draw().match(/class="block"/g)).toHaveLength(3)
  vi.unstubAllGlobals()
})
