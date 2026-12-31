import { expect, it } from 'vitest'
import { notify, useNotices } from './notices'

it('keeps a second, quieter answer beside the first, and the next notice about the same thing takes its place', () => {
  const said: string[] = []
  notify('Reading suggests arxiv.org.', { stays: true, about: 'page', action: { label: 'Open', run: () => said.push('open') }, other: { label: 'Not now', run: () => said.push('not now') } })
  const [one] = useNotices.getState()
  expect([one?.action?.label, one?.other?.label]).toEqual(['Open', 'Not now'])
  one!.other!.run()
  expect(said).toEqual(['not now'])
  notify('Reading suggests example.org.', { about: 'page' })
  expect(useNotices.getState().map(({ title, other }) => [title, other])).toEqual([['Reading suggests example.org.', undefined]])
})
