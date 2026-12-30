import { useDesktop } from '@/models/desktop'
import { defineSettingsSection, part } from '@/models/registry'
import { platform } from '@/services/platform'
import { site } from '@/services/site'

defineSettingsSection({
  id: 'notifications',
  label: 'Notifications',
  row: 'notifications',
  useSign: () => (useDesktop((s) => (s.state?.prefs.notify.pausedUntil ?? 0) > Date.now()) ? 'Paused' : undefined),
  words: 'alerts',
  rows: [
    { anchor: 'matrix', label: 'Email and push notices', words: 'emails push phone billing approvals security automations unsubscribe' },
    { anchor: 'pause', label: 'Pause notifications', words: 'quiet mute snooze silence do not disturb focus test', visible: () => platform().has.desktop },
    { anchor: 'computer', label: 'Notifications on this computer', words: 'desktop sound banner your work sessions finished done failed errors needs you input mute desktop pull requests cloud', visible: () => platform().has.desktop },
    { anchor: 'web-push', label: 'Push in this browser', words: 'push notifications web closed background', visible: () => !!site },
    { anchor: 'month-report', label: 'Monthly usage report', words: 'email summary spend' },
    { anchor: 'muted', label: 'Muted sessions', words: 'unmute silence', minor: true, visible: () => platform().has.desktop },
  ],
  component: part(() => import('./Notifications').then((m) => m.Notifications)),
})
