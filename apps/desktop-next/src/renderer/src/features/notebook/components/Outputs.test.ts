import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import { find, indexText } from '../find'
import { parts } from '../parts'
import type { Output } from '../notebook'
import { Current } from './FindBar'
import { Outputs } from './Outputs'

function render(outputs: Output[], words: string) {
  const sections = indexText(parts([{ at: 1, key: 'one', kind: 'code', source: '', outputs }]))
  const [value] = find(sections, words).hits
  return renderToStaticMarkup(createElement(Current.Provider, { value }, createElement(Outputs, { at: 1, outputs })))
}

it('reveals a later result without mounting the intervening outputs', () => {
  const outputs: Output[] = Array.from({ length: 1000 }, (_, n) => ({ kind: 'text', from: 'result', text: 'answer ' + (n + 1) }))
  expect(render(outputs, '')).not.toContain('answer 51')
  expect(render(outputs, 'answer 51')).toContain('answer 51')
  const last = render(outputs, 'answer 1000')
  expect(last).toContain('answer 1000')
  expect(last).not.toContain('answer 999')
})

it('shows a hidden log match as inert text', () => {
  const output: Output = { kind: 'text', from: 'stdout', text: 'log\n'.repeat(500) + '<script>needle</script>' }
  expect(render([output], '')).not.toContain('needle')
  expect(render([output], 'needle')).toContain('&lt;script&gt;needle&lt;/script&gt;')
})

it('shows a match below the cut of an HTML or unsupported output', () => {
  const plain = 'row\n'.repeat(50) + 'needle'
  const outputs: Output[] = [
    { kind: 'html', html: '<table></table>', scripts: false, plain },
    { kind: 'unsupported', type: 'application/x-frame', plain },
  ]
  for (const output of outputs) expect(render([output], 'needle'), output.kind).toContain('needle')
})
