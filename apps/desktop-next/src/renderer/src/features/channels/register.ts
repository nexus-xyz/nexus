import type { Inbox } from './activity'
import { defineRoute } from '@/models/navigation'
import { defineOverlay, part } from '@/models/registry'

declare module '@/models/navigation/route' {
  interface Routes {
    /** `message`: the one to go to, in its thread or among the first messages. */
    channel: { channel: string; thread?: string; message?: string }
    channels: { view?: Inbox }
  }
}
declare module '@/models/registry' {
  interface Overlays {
    'new-channel': object
    'new-direct-message': object
    slack: object
  }
}
defineRoute({ id: 'channel', path: '/channel/:channel', title: 'Channel', needs: 'channels', component: part(() => import('./components/ChannelView').then((m) => m.ChannelView)) })
defineRoute({ id: 'channels', path: '/channels', title: 'Channels', needs: 'channels', component: part(() => import('./components/ChannelsHome').then((m) => m.ChannelsHome)) })
defineOverlay({ id: 'new-channel', component: part(() => import('./components/NewChannel').then((m) => m.NewChannel)) })
defineOverlay({ id: 'new-direct-message', component: part(() => import('./components/NewDirectMessage').then((m) => m.NewDirectMessage)) })
defineOverlay({ id: 'slack', component: part(() => import('./components/Slack').then((m) => m.Slack)) })
