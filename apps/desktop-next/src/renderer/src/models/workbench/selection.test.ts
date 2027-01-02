import { expect, test } from 'vitest'
import { readDraft } from '../drafts'
import { ideSizes, enterIde, setIdeSizes } from '../ide'
import { type Route, useNavigation } from '../navigation'
import { useBotPlace } from './place'
import { addSelection, offerSelection, selected, type Source } from './selection'

const source = (kind: Source['kind'], text: string, focused = false): Source => ({ place: 's', kind, focused: () => focused, read: () => (text ? { text, label: kind } : undefined) })

test('the one with the cursor goes first, then code, then a terminal', () => {
  const stop = [offerSelection(source('terminal', 'out')), offerSelection(source('code', 'code'))]
  expect(selected('s')?.text).toBe('code')
  stop.push(offerSelection(source('terminal', 'mine', true)))
  expect(selected('s')?.text).toBe('mine')
  expect(selected('other')).toBeUndefined()
  stop.forEach((one) => one())
  expect(selected('s')).toBeUndefined()
})

test('it goes to the message box, and the session comes back beside the editor', () => {
  const stop = offerSelection(source('code', 'x'))
  enterIde('s')
  setIdeSizes({ session: false })
  addSelection('s')
  expect(readDraft('s')).toBe('code\n```\nx\n```\n\n')
  expect(ideSizes().session).toBe(true)
  stop()
  addSelection('s')
  expect(readDraft('s')).toBe('code\n```\nx\n```\n\n')
})

test("on a bot's page it goes to the bot's message box", () => {
  const stop = offerSelection({ ...source('code', 'y'), place: 'b-session' })
  useNavigation.setState({ route: { name: 'bot', params: { bot: 'b1' } } as Route })
  useBotPlace.setState({ bot: 'b1', session: 'b-session' })
  addSelection('b-session')
  expect(readDraft('bot:b1')).toBe('code\n```\ny\n```\n\n')
  expect(readDraft('b-session')).toBe('')
  stop()
})
