// Lenient readers for Gateway's answers, as nexus-client reads them: a missing or odd field is empty, and a bad item of
// a list is left out. Not a domain: it adds no call.
import { GatewayError } from '../gateway'
import type { RestHandlers } from './api'

/** A missing endpoint means the feature is unavailable. Other failures must reach the view for retry. */
export function nullIfMissing(error: unknown): null {
  if (error instanceof GatewayError && error.status === 404) return null
  throw error
}

export type Obj = Record<string, unknown>
export const obj = (value: unknown): Obj => (typeof value === 'object' && value !== null && !Array.isArray(value) ? (value as Obj) : {})
export const str = (value: unknown): string => (typeof value === 'string' ? value : '')
export const num = (value: unknown): number | undefined => {
  const n = typeof value === 'string' && value.trim() !== '' ? Number(value) : value
  return typeof n === 'number' && Number.isFinite(n) ? n : undefined
}
export const bool = (value: unknown): boolean => value === true
/** The objects of a list: the value itself, or the list under one of `keys`. */
export const list = (value: unknown, ...keys: string[]): Obj[] => {
  const found = Array.isArray(value) ? value : keys.map((key) => obj(value)[key]).find(Array.isArray)
  return ((found as unknown[] | undefined) ?? []).filter((one): one is Obj => typeof one === 'object' && one !== null)
}
export const strings = (value: unknown): string[] => (Array.isArray(value) ? value.filter((one): one is string => typeof one === 'string') : [])
/** A path segment. */
export const seg = encodeURIComponent
/** `?a=1&b=2`, without what is empty. */
export const query = (params: Record<string, string | number | boolean | undefined>): string => {
  const text = new URLSearchParams(Object.entries(params).flatMap(([key, value]) => (value === undefined || value === '' ? [] : [[key, String(value)]]))).toString()
  return text ? `?${text}` : ''
}

export default {} satisfies RestHandlers
