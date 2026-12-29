import { cn } from '@/lib/cn'
import google from './assets/google.svg?url&no-inline'

// The marks of the services that connectors reach. One of a single colour is a shape from the GPUI app
// (apps/desktop/assets/connectors in this repository), and one of many is drawn as it is. Each is a trademark of its owner: see NOTICE. A service without
// one gets the mark that Gateway's catalog has for it, else the first letter of its name. Imported from here, not from `ui`: they are no part of the first load.

const FILES = import.meta.glob<string>('./assets/services/*.svg', { query: '?url&no-inline', import: 'default', eager: true })
const plain = (name: string) => name.toLowerCase().replace(/[^a-z0-9]/g, '')
const SRC: Record<string, string> = { google, ...Object.fromEntries(Object.entries(FILES).map(([path, src]) => [plain(path.split('/').at(-1)!.replace('.svg', '')), src])) }

/** Marks with colours of their own. */
const WHOLE = new Set(['google', 'slack', 'figma', 'googledrive', 'gmail', 'googlecalendar', 'chrome', 'gitlab', 'airtable', 'postgres', 'shopify', 'cloudflare', 'posthog', 'googlecontacts', 'googletasks', 'microsofttodo', 'onedrive', 'outlook', 'salesforce', 'teams'])
/** The colour of each other mark. Without one: the text's. */
const COLORS: Record<string, string> = {
  linear: '#5e6ad2',
  stripe: '#635bff',
  atlassian: 'light-dark(#0052cc, #4c9aff)',
  jira: 'light-dark(#0052cc, #4c9aff)',
  asana: '#f06a6a',
  bitbucket: 'light-dark(#0052cc, #4c9aff)',
  datadog: 'light-dark(#632ca6, #a27ee0)',
  dropbox: '#0061ff',
  googlesheets: '#34a853',
  hubspot: '#ff7a59',
  okta: '#007dc1',
  pagerduty: '#06ac38',
  quickbooks: '#2ca01c',
  snowflake: '#29b5e8',
  zoom: '#0b5cff',
  context7: '#059669',
  firecrawl: '#fa5d19',
}

interface Of {
  id: string
  name: string
  /** The catalog's own mark: a path in a box of 24. */
  drawn?: string
}
const keyOf = ({ id, name }: Of) => [id, name].map(plain).find((one) => Object.hasOwn(SRC, one))
/** Whether the app has this service's mark itself. */
export const hasServiceMark = (id: string, name = id) => keyOf({ id, name }) !== undefined

/** The mark alone, for a line of text. `size`: its class. */
export function ServiceGlyph({ size = 'size-5', ...of }: Of & { size?: string }) {
  const key = keyOf(of)
  if (key && WHOLE.has(key)) return <img src={SRC[key]} alt="" className={cn(size, 'shrink-0 object-contain')} />
  if (key) return <span aria-hidden className={cn(size, 'inline-block shrink-0 text-foreground')} style={{ backgroundColor: COLORS[key] ?? 'currentColor', mask: `url("${SRC[key]}") center / contain no-repeat` }} />
  return of.drawn ? <svg aria-hidden viewBox="-2 -2 28 28" className={cn(size, 'shrink-0 fill-foreground')}><path d={of.drawn} /></svg> : of.name.slice(0, 1).toUpperCase()
}

/** A service's mark in a tile. It stands before the service's name, so it says nothing by itself. */
export function ServiceMark({ className, ...of }: Of & { className?: string }) {
  return (
    <span aria-hidden className={cn('flex size-8 shrink-0 items-center justify-center rounded-control bg-control text-sm font-medium text-muted-foreground shadow-raised', className)}>
      <ServiceGlyph {...of} />
    </span>
  )
}
