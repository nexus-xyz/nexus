import { useLists } from '@/models/sessions'

export function useProjectNames() {
  const projects = useLists((s) => s.projects)
  return (id: string) => projects.find((one) => one.id === id)?.name ?? "a project you can't open"
}
