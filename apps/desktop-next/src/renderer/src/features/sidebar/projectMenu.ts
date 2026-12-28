import { Archive, Pencil, Trash2 } from 'lucide-react'
import { notify } from '@/models/notices'
import { openOverlay } from '@/models/overlay'
import { defineMenuItem, defineOverlay, part } from '@/models/registry'
import { archiveProject, localProject } from './projects'
import { useRenamingProject } from './sections'

declare module '@/models/registry' {
  interface Overlays {
    'delete-project': { project: string }
  }
}
defineOverlay({ id: 'delete-project', component: part(() => import('./components/DeleteProject').then((m) => m.DeleteProject)) })

const when = ({ project }: { project: string }) => localProject(project)

defineMenuItem({ id: 'project.rename', menu: 'project', order: 30, label: 'Rename', icon: Pencil, movesFocus: true, when, run: ({ project }) => useRenamingProject.setState({ project }) })
defineMenuItem({
  id: 'project.archive',
  menu: 'project',
  group: 4,
  order: 10,
  label: 'Archive project',
  icon: Archive,
  when,
  run: ({ project }) =>
    void archiveProject(project, true).then((done) => done && notify('Project archived', { action: { label: 'Undo', run: () => void archiveProject(project, false) } })),
})
defineMenuItem({ id: 'project.delete', menu: 'project', group: 4, order: 20, label: 'Delete project…', icon: Trash2, destructive: true, movesFocus: true, when, run: ({ project }) => openOverlay('delete-project', { project }) })
