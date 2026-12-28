import { visible } from './visible'

const MOST = 140
const LEAST = 12

/**
 * One line from a description that was written for a model: its first sentence, without code marks and line breaks. One
 * that is too long ends where a part of it ends. The whole text has to stay in reach where a person decides something by it.
 */
export function brief(text: string): string {
  const plain = visible(text).replace(/[`*]+/g, '').replace(/\s+/g, ' ').trim()
  const sentence = /^.+?[.!?](?=\s+["'(]?\p{Lu}|$)/u.exec(plain)?.[0] ?? plain
  const said = sentence.replace(/^\p{Ll}/u, (first) => first.toUpperCase())
  if (said.length <= MOST) return said
  const start = said.slice(0, MOST)
  const at = [/^.*?(?=[:;] )/, /^.*(?=, )/, /^.*(?= )/].map((part) => part.exec(start)?.[0] ?? '').find((part) => part.length >= LEAST)
  return `${at ?? start}…`
}
