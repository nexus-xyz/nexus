import { defineLater } from './api'

// Gateway's projects, as crates/nexus-client/src/projects.rs names the routes and nexus-desktop-models reads them.

export interface ProjectRepo {
  /** Gateway's key for it, `github:<id>`. */
  key: string
  name: string
  /** '': the default branch. */
  base: string
}
export interface GatewayProject {
  id: string
  name: string
  personal: boolean
  admin: boolean
  repos: ProjectRepo[]
}
export type Role = 'member' | 'admin'
export type SubjectKind = 'user' | 'team'
export interface Subject {
  kind: SubjectKind
  id: string
}
export interface ProjectMember extends Subject {
  role: Role
  slug: string
}
/** Someone who can be added: a person of the organization, or a team. */
export interface Candidate extends Subject {
  name: string
  detail: string
  /** An owner or admin of the organization is an admin of every project already. */
  orgAdmin: boolean
}
export interface LinkedRepo {
  key: string
  name: string
}
export interface SecretName {
  name: string
  by: string
  at?: number
}
export interface SetupVersion {
  version: number
  by: string
  at?: number
}
export interface ProjectSetup {
  status: 'unknown' | 'verifying' | 'ok' | 'failed'
  version: number
  script: string
  checkedVersion: number
  commit: string
  checkedAt?: number
  failedStep: string
  /** The check never cloned the repositories: Nexus's own GitHub connection is missing. */
  needsGithub: boolean
}

type One = { project: string }
declare module './api' {
  interface RestApi {
    /** Every one that the person can see. */
    'projects.all': { params: void; result: GatewayProject[] }
    'projects.get': { params: One; result: GatewayProject }
    'projects.create': { params: { name: string; personal: boolean }; result: GatewayProject }
    'projects.rename': { params: One & { name: string }; result: void }
    'projects.delete': { params: One; result: void }
    /** Null: the server keeps no description yet. */
    'projects.description': { params: One; result: string | null }
    /** False: the server keeps no description yet. */
    'projects.saveDescription': { params: One & { text: string }; result: boolean }
    /** The repositories that the organization linked. */
    'projects.linkedRepos': { params: void; result: LinkedRepo[] }
    /** Adds it, or changes the branch that cloud machines clone. `base` null: the default branch. */
    'projects.setRepo': { params: One & { repo: string; base?: string | null }; result: void }
    'projects.removeRepo': { params: One & { repo: string }; result: void }
    'projects.members': { params: One; result: ProjectMember[] }
    'projects.candidates': { params: void; result: Candidate[] }
    'projects.setMember': { params: One & Subject & { role: Role }; result: void }
    'projects.removeMember': { params: One & Subject; result: void }
    /** Names only. No route returns a value. */
    'projects.secrets': { params: One; result: SecretName[] }
    'projects.setSecret': { params: One & { name: string; value: string }; result: void }
    'projects.removeSecret': { params: One & { name: string }; result: void }
    'projects.setup': { params: One; result: ProjectSetup }
    /** Newest first. */
    'projects.setupVersions': { params: One; result: SetupVersion[] }
    'projects.saveSetup': { params: One & { script: string }; result: void }
    'projects.checkSetup': { params: One; result: void }
    /** Null: this organization has them off. */
    'projects.instructions': { params: One; result: { text: string } | null }
    'projects.saveInstructions': { params: One & { text: string }; result: void }
  }
}

export default defineLater<'projects'>({
  'projects.all': true,
  'projects.get': true,
  'projects.create': true,
  'projects.rename': true,
  'projects.delete': true,
  'projects.description': true,
  'projects.saveDescription': true,
  'projects.linkedRepos': true,
  'projects.setRepo': true,
  'projects.removeRepo': true,
  'projects.members': true,
  'projects.candidates': true,
  'projects.setMember': true,
  'projects.removeMember': true,
  'projects.secrets': true,
  'projects.setSecret': true,
  'projects.removeSecret': true,
  'projects.setup': true,
  'projects.setupVersions': true,
  'projects.saveSetup': true,
  'projects.checkSetup': true,
  'projects.instructions': true,
  'projects.saveInstructions': true,
}, async () => (await import('./projects/calls')).default)
