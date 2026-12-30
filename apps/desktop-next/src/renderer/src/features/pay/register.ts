import { defineSlot, part } from '@/models/registry'
import { site } from '@/services/site'

// It waits for the server's answer before it shows, so it is no part of the first load.
defineSlot({ slot: 'session.tray', id: 'pay.notice', order: 5, component: part(() => import('./Notice').then((m) => m.SessionPay)) })
// In a browser, New session says it too, as the website's own home does.
if (site) defineSlot({ slot: 'home.below', id: 'pay.home', order: 0, fixed: true, component: part(() => import('./Pay').then((m) => m.HomePay)) })
