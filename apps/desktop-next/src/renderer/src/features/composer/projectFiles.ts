import type { ProjectFileMatch } from '@shared/nexus-kit/protocol/types'

/** Where "@" finds files before the session exists: a project's folder on this computer. */
export interface ProjectFiles {
  /** The project on this computer, by its id. None: the project has no copy here. */
  project?: string
  /** The organization's project's repositories, as GitHub's `owner/name`: only their clones count. None: the whole folder. */
  repositories: readonly string[]
  /** The first message goes to the cloud. */
  cloud: boolean
}

/** What a new session can be told of `matches`. A cloud session has only what git tracks, at its path on the cloud machine. */
export function mentionable(matches: readonly ProjectFileMatch[], cloud: boolean): string[] {
  if (!cloud) return matches.map(({ path }) => path)
  return matches.flatMap(({ tracked, cloudPath }) => (tracked && cloudPath ? [cloudPath] : []))
}

/** `github.com/acme/web` as GitHub's `acme/web`. Another host's repository is no clone a cloud machine makes. */
export const ownerAndName = (repositories: readonly string[] = []) => repositories.flatMap((key) => (/^github\.com\//i.test(key) ? [key.slice('github.com/'.length)] : []))
