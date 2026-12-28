import { Building2, FolderCog, FolderPlus, Shield } from 'lucide-react'
import { useAccount } from '@/models/account'
import { defineRoute, navigate } from '@/models/navigation'
import { openOverlay } from '@/models/overlay'
import { defineCommand, defineMenuItem, defineOverlay, part } from '@/models/registry'
import { useLists } from '@/models/sessions'
import { platform } from '@/services/platform'

declare module '@/models/navigation/route' {
  interface Routes {
    project: { project: string; tab?: string }
  }
}
declare module '@/models/registry' {
  interface Overlays {
    'new-project': object
    /** `onDone`: what follows a clone. Absent: a new session in it. */
    'clone-project': { onFolder(): void; source?: string; onDone?(project: string): void }
    'add-to-org': object
    'folder-settings': { project: string }
  }
}

const shared = (project: string) => useLists.getState().projects.find(({ id }) => id === project)?.server === 'cloud'

defineRoute({ id: 'project', path: '/project/:project', title: 'Project', component: part(() => import('./ProjectPage').then((m) => m.ProjectPage)) })
defineOverlay({ id: 'new-project', component: part(() => import('./NewProject').then((m) => m.NewProject)) })
defineCommand({ id: 'project.new', label: 'New project…', icon: FolderPlus, group: 'Projects', when: () => useAccount.getState().auth.status === 'signed-in', run: () => openOverlay('new-project', {}) })
defineMenuItem({ id: 'project.settings', menu: 'project', group: 4, order: 5, label: 'Project settings', icon: FolderCog, when: ({ project }) => shared(project), run: ({ project }) => navigate('project', { project }) })
defineOverlay({ id: 'clone-project', component: part(() => import('./CloneDialog').then((m) => m.CloneDialog)) })
defineOverlay({ id: 'add-to-org', component: part(() => import('./AddToOrg').then((m) => m.AddToOrg)) })
const canAddToOrg = () => useAccount.getState().auth.status === 'signed-in' && platform().has.localEngine
defineCommand({ id: 'project.add-to-org', label: 'Add projects to the organization…', icon: Building2, group: 'Projects', when: canAddToOrg, run: () => openOverlay('add-to-org', {}) })
defineOverlay({ id: 'folder-settings', component: part(() => import('./FolderSettings').then((m) => m.FolderSettingsDialog)) })
const local = (project: string) => platform().has.localEngine && useLists.getState().projects.find(({ id }) => id === project)?.server === 'local'
defineMenuItem({ id: 'project.folder', menu: 'project', group: 4, order: 6, label: 'Trust and memory…', icon: Shield, movesFocus: true, when: ({ project }) => local(project), run: ({ project }) => openOverlay('folder-settings', { project }) })
