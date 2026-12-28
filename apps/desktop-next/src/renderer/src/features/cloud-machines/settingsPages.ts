import { defineSettingsSection, part } from '@/models/registry'
import { platform } from '@/services/platform'
import { queryClient } from '@/services/query'

/** "Your own cloud" is for those who may change the organization's settings, on a Gateway that offers one of its clouds. */
const ownCloudShown = () =>
  !!queryClient.getQueryData<{ permissions: string[] }>(['me'])?.permissions.includes('org.settings') && [['ownClouds', 'boat'], ['ownClouds', 'daytona']].some((queryKey) => queryClient.getQueryData(queryKey) !== null)

defineSettingsSection({ id: 'cloud-machines', label: 'Cloud machines', row: 'cloud', order: 10, account: true, words: 'cloud machines remote vm sandbox wake', rows: [{ anchor: 'now', label: 'Your machines', words: 'running asleep stop wake cloud' }, { anchor: 'setup', label: 'GitHub in the cloud', words: 'push pull requests commits in your name' }, { anchor: 'cloud-plans', label: 'Your plans in the cloud', words: 'claude chatgpt subscription pays cloud session' }, { anchor: 'local-runner', label: 'Your computer for cloud sessions', words: 'cloud session starts sessions on my computer local subsessions runner mac', visible: () => platform().has.localEngine }, { anchor: 'own-cloud', label: 'Your own cloud', words: 'boat boat.dev daytona own cloud account provider bills you', visible: ownCloudShown }], component: part(() => import('./CloudMachines').then((m) => m.CloudMachines)) })
defineSettingsSection({ id: 'servers', label: 'Servers', row: 'advanced', order: 30, under: 'Your own Linux machines, over SSH', visible: () => platform().has.localEngine, words: 'ssh linux host remote', component: part(() => import('./Servers').then((m) => m.Servers)) })
defineSettingsSection({
  id: 'cloud-sleep',
  label: 'Sleep',
  row: 'cloud',
  order: 20,
  account: true,
  under: 'When cloud machines sleep and what keeps them awake',
  words: 'keep awake idle hold',
  rows: [
    { anchor: 'sleep', label: 'Sleep after', words: 'when cloud machines sleep wait for your answer' },
    { anchor: 'keeps', label: 'Keep cloud machines awake for', words: 'what keeps a cloud machine awake background commands browser previews' },
    { anchor: 'holds', label: 'Maximum time awake', words: 'longest hold cloud machine limit' },
  ],
  component: part(() => import('./KeepAwake').then((m) => m.CloudAwake)),
})
