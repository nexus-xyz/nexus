import { expect, it } from 'vitest'
import { withoutTitles } from './titles'

const times = (text: string, words: string) => text.split(words).length - 1

it('counts what cmd.exe answers, and not its title', () => {
  // As it came on Windows.
  const came = 'C:\\bakery>echo said ^before-it\r\n\x1b]0;Administrator: C:\\Windows\\system32\\cmd.exe - echo  said before-it\x07\x1b[?25h\x1b[?25lsaid before-it\x1b[8;1HC:\\bakery>\x1b]0;Administrator: C:\\Windows\\system32\\cmd.exe\x07\x1b[?25h'
  expect(times(came, 'said before-it')).toBe(2)
  expect(withoutTitles(came)).toBe('C:\\bakery>echo said ^before-it\r\n\x1b[?25h\x1b[?25lsaid before-it\x1b[8;1HC:\\bakery>\x1b[?25h')
})
it('knows both ends of a title, and one that has not ended', () => {
  expect(withoutTitles('a\x1b]2;said it\x1b\\b')).toBe('ab')
  for (const cut of ['', '\x1b']) expect(withoutTitles(`a\x1b]0;said it${cut}`)).toBe('a')
})
