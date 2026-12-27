import { describe, expect, it } from 'vitest'
import { quoteBlock, segments, withQuotes } from './quote'

describe('quotes', () => {
  it('quotes each line and keeps one gap between paragraphs', () => {
    expect(quoteBlock('\n one \r\n\n\ntwo\n\n')).toBe('>  one\n>\n> two')
    expect(quoteBlock(' \n ')).toBe('')
  })

  it('sends the passages with their replies, then the text, and reads them back', () => {
    const sent = withQuotes([{ quote: 'first', text: 'why?' }, { quote: 'second', text: '' }], ' and also ')
    expect(sent).toBe('> first\n\nwhy?\n\n> second\n\nand also')
    expect(segments(sent).map((part) => [part.quote, part.text])).toEqual([[true, 'first'], [false, 'why?'], [true, 'second'], [false, 'and also']])
    expect(segments('```\n> not a quote\n```')).toEqual([{ quote: false, text: '```\n> not a quote\n```' }])
  })
})
