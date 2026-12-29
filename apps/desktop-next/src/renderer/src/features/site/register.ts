import { Globe } from 'lucide-react'
import { asWebsite } from '@shared/siteAddress'
import { defineCommand, defineMenuItem } from '@/models/registry'
import { call } from '@/services/platform'
import { site } from '@/services/site'

// Only in a browser on the website: the ways to its pages that this app does not draw, and notifications of a tab that
// the person does not look at.

const MORE = { label: 'More on Nexus', icon: Globe }
site?.links?.forEach(({ id, label, path }, order) => {
  // The app has these itself: Nexus in the sidebar, and Apps in Settings.
  if (id === 'assistant' || id === 'apps') return
  // In a tab of its own: this one keeps the place.
  const run = () => void call('app.openExternal', { url: `${location.origin}${asWebsite(path)}` })
  defineCommand({ id: `site.${id}`, label, icon: Globe, group: MORE.label, order, run })
  defineMenuItem({ id: `person.site.${id}`, menu: 'person', label, icon: Globe, under: MORE, order: 30 + order, run })
})
// What a customer signs and what happens to their data, as in the website's own menu.
const LEGAL = [
  { id: 'privacy', label: 'Privacy policy', url: 'https://nexus.inc/legal/privacy' },
  { id: 'terms', label: 'Customer terms', url: 'https://nexus.inc/legal/customer-terms' },
]
if (site)
  LEGAL.forEach(({ id, label, url }, order) => {
    const run = () => void call('app.openExternal', { url })
    defineCommand({ id: `site.${id}`, label, icon: Globe, group: MORE.label, order: 50 + order, run })
    defineMenuItem({ id: `person.site.${id}`, menu: 'person', label, icon: Globe, under: MORE, order: 80 + order, run })
  })
if (site) void import('./notices').then(({ startTabNotices }) => startTabNotices())
// Push in this browser belongs to who is signed in, in the organization that is open. Most people have none, and load nothing.
if (site && 'Notification' in window && Notification.permission === 'granted') void import('@/services/webPush').then(({ renewWebPush }) => renewWebPush()).catch(() => {})
