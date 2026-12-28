import { expect, it } from 'vitest'
import { wordsOfMany, wordsOfOne, wordsOfStayed } from './deleteWords'

const LOST = [undefined, 'uncommitted', 'unpushed', 'unknown', 'unchecked', 'asleep', 'silent', 'asked'] as const

it('one session, on a server that deletes everything', () => {
  expect(wordsOfOne('silent', false)).toBe("Couldn't check for work that isn't on GitHub, because the machine didn't answer. If you delete this session, its machine and everything on it are deleted too.")
  for (const lost of LOST) {
    expect(wordsOfOne(lost, false)).toContain('its machine and everything on it are deleted too')
    expect(wordsOfOne(lost, false)).not.toContain('copy')
  }
})

it('one session, on a server that does not say so: nothing is promised about the machine', () => {
  expect(wordsOfOne('silent', true)).toBe("Couldn't check for work that isn't on GitHub, because the machine didn't answer. If you delete this session, you can't get that work back. A copy of its history stays on the server.")
  for (const lost of LOST) {
    expect(wordsOfOne(lost, true)).toContain('A copy of its history stays on the server.')
    expect(wordsOfOne(lost, true)).not.toMatch(/deleted/)
  }
})

it('tells changes that are not committed from commits that are not pushed, and from not knowing', () => {
  expect(wordsOfOne('uncommitted', false)).toContain("It has changes that aren't committed.")
  expect(wordsOfOne('unpushed', false)).toContain("It has commits that aren't on GitHub.")
  expect(wordsOfOne('unknown', false)).toContain("Couldn't tell whether")
  expect(wordsOfMany({ all: 2, lost: ['uncommitted', 'unpushed'], copies: 0, stays: false })).toContain('2 of them have work')
})

it('several, on both servers', () => {
  expect(wordsOfMany({ all: 2, lost: ['silent', 'asleep'], copies: 0, stays: false })).toBe("Their history is deleted. 2 of them may have work that isn't on GitHub, and it is deleted too.")
  expect(wordsOfMany({ all: 2, lost: ['silent', 'unpushed'], copies: 2, stays: true })).toBe("2 of them may have work that isn't on GitHub, and you can't get it back. A copy of their history stays on the server.")
  expect(wordsOfMany({ all: 5, lost: ['unpushed'], copies: 2, stays: true })).toBe("1 of them has work that isn't on GitHub, and you can't get it back. A copy of the history of 2 of them stays on the server. The history of the others is deleted.")
  expect(wordsOfMany({ all: 3, lost: [], copies: 0, stays: false })).toBe('Their history is deleted.')
  expect(wordsOfMany({ all: 1, lost: [], copies: 0, stays: false })).toBe('Its history is deleted.')
})

it('several, where some cannot be deleted', () => {
  expect(wordsOfMany({ all: 2, lost: [], copies: 0, stays: false, kept: 1 })).toBe("1 of them can't be deleted yet, so it stays. The history of the others is deleted.")
  expect(wordsOfMany({ all: 3, lost: ['unpushed'], copies: 2, stays: true, kept: 2 })).toBe("1 of them has work that isn't on GitHub, and you can't get it back. A copy of the history of 2 of them stays on the server. 2 of them can't be deleted yet, so they stay.")
  expect(wordsOfMany({ all: 0, lost: [], copies: 0, stays: false, kept: 2 })).toBe("They can't be deleted yet.")
})

it('names what stayed, and how to delete it alone', () => {
  expect(wordsOfStayed(['A'])).toEqual(["“A” wasn't deleted", "It may have work that isn't on GitHub. To delete it anyway, choose Delete in its menu."])
  expect(wordsOfStayed(['A', 'B', 'C'])).toEqual(["3 sessions weren't deleted", "“A”, “B” and “C” may have work that isn't on GitHub. To delete one anyway, choose Delete in its menu."])
})
