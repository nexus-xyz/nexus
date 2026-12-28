/**
 * The project a link's repository is. An engine that names the repositories of its projects says it for sure. For the
 * others it goes by the name, and the note says so, because another repository can have the same name. `missing`: no
 * project has it.
 */
export function match(repo: string, projects: readonly { id: string; name: string; repositories?: string[] }[]): { project?: string; note?: string; missing?: true } {
  const holds = projects.find(({ repositories = [] }) => repositories.some((one) => one.toLowerCase() === repo.toLowerCase()))
  if (holds) return { project: holds.id }
  const last = repo.split('/').at(-1)!.toLowerCase()
  const same = projects.filter(({ name }) => name.trim().toLowerCase() === last)
  if (same.length === 1) return { project: same[0]!.id, note: `The link is for ${repo}. “${same[0]!.name}” has the same name. Check that it's the right project.` }
  if (same.length > 1) return { note: `The link is for ${repo}. More than one of your projects has that name, so pick one.` }
  return { missing: true, note: `The link is for ${repo}, and no project here has that name. Pick one, or clone it.` }
}
