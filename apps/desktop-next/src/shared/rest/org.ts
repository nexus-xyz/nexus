import { defineLater } from './api'

export interface OrgSettings {
  memberChoices?: Record<string, { by: string; on?: boolean } | undefined>
  /** Null on a Gateway without the setting. */
  retentionDays: number | null
  defaultRetentionDays: number | null
  agentSubscriptions: boolean
  requireDeviceApprovals: boolean | null
  searchEngine: string | null
  /** The model that runs every search; 'default' is the session's own. Undefined on a Gateway without the setting. */
  searchModel?: string
  /** A domain list or zero data retention is set, and Gateway runs no search then. */
  searchHeldBack: boolean
  /** The organization locked whether its people see conversations of other coding agents. No `on`: each keeps their own choice. */
  historyLock?: { by: string; on?: boolean }
  /** The same for error reports. */
  errorLock?: { by: string; on?: boolean }
  /** What Nexus may keep about a person. Locked without `on: true`, nothing new is saved. */
  memoryLock?: { by: string; on?: boolean }
  /** How long a cloud machine stays awake after its agent stops. Null: this server has no such setting. */
  sleep: { minutes: number; usual: number } | null
  /** Where cloud machines may connect. `set` null: as the server is set up. Null: this server has no such setting. */
  network: { set: { mode: 'open' | 'allow'; hosts: string[] } | null } | null
  /** Places that members' phone apps leave out. Undefined: the server has no such setting. */
  mobileHidden?: string[]
  /** Coding sessions that sync. Null on a Gateway without the setting; a part that it lacks is undefined. */
  synced?: { content: string; watching?: boolean; browser?: boolean; cloudHistory?: boolean } | null
  /** Who can use incognito chats. Undefined: the Gateway does not report the setting. */
  incognito?: 'allowed' | 'required' | 'off'
  sharing: { external: string; who: string; code: boolean; continue: boolean; pagesSupported: boolean; pages: boolean; pagesPublic: boolean; pagesQueries: boolean; maxDays: number | null; required: boolean; allow: string[]; deny: string[] } | null
}
/** Where the organization's cloud machines run. */
export interface Placement {
  where: 'nexus_and_own' | 'own_only' | 'nexus_only'
  /** 'nexus', or the id of one of `providers`: where new sessions start. */
  starts: string
  /** The organization's own clouds. */
  providers: { id: string; name: string }[]
}
export interface Repository {
  fullName: string
  branch: string
  private: boolean
  account: string
  url: string
  /** Empty: not told. */
  linkedAt?: string
}
export interface DesignSystem {
  id: string
  name: string
  isDefault: boolean
  builtIn: boolean
  tokens: number
  components: number
}

export interface DesignVariable {
  /** `--brand` */
  name: string
  value: string
  /** `:root`, or a theme such as `[data-theme="dark"]`. */
  selector: string
  kind: 'color' | 'length' | 'font' | 'other'
}
export interface DesignDetail {
  variables: DesignVariable[]
  /** Markdown for the agent. */
  notes: string
  components: string[]
}

declare module './api' {
  interface RestApi {
    'org.identity': { params: { name: string } | { imageUrl: null } | { data: string; type: string }; result: { name: string; logo: string } }
    'org.managers': { params: void; result: string[] | null }
    'org.manager': { params: { user: string; allow: boolean }; result: void }
    'org.settings': { params: void; result: OrgSettings }
    /** One setting by its name on Gateway. */
    'org.setSetting': { params: { name: string; value: unknown }; result: void }
    /** Null: this server has no such setting, or the person may not see it. */
    'org.placement': { params: void; result: Placement | null }
    'org.setPlacement': { params: { placement?: Placement['where']; defaultProvider?: string }; result: void }
    'org.reviewLevel': { params: void; result: { level: string; usual: boolean } }
    'org.setReviewLevel': { params: { level: string }; result: void }
    'org.repositories': { params: void; result: { configured: boolean; installUrl: string; repositories: Repository[] } }
    /** The page at GitHub where the person picks repositories. `connects`: the same trip also connects their own account. */
    'org.installGithub': { params: void; result: { url: string; connects: boolean } }
    'org.designSystems': { params: void; result: DesignSystem[] }
    'org.designSystem': { params: { id: string }; result: DesignDetail }
    'org.makeDefaultDesignSystem': { params: { id: string }; result: void }
  }
}

export default defineLater<'org'>(
  { 'org.identity': true, 'org.managers': true, 'org.manager': true, 'org.settings': true, 'org.setSetting': true, 'org.placement': true, 'org.setPlacement': true, 'org.reviewLevel': true, 'org.setReviewLevel': true, 'org.repositories': true, 'org.installGithub': true, 'org.designSystems': true, 'org.designSystem': true, 'org.makeDefaultDesignSystem': true },
  // Only its pages need these, so they load with the first call.
  async () => (await import('./org/calls')).default,
)
