import { defineSettingsSection, part } from '@/models/registry'
import { useLists } from '@/models/sessions'
import { platform } from '@/services/platform'

const computer = { row: 'advanced', visible: () => platform().has.localEngine } as const
defineSettingsSection({ ...computer, id: 'gateways', label: 'Nexus server', order: 20, under: 'The server this app connects to', words: 'gateways connection address url nexus_url self hosted', component: part(() => import('./Gateways').then((m) => m.Gateways)) })
defineSettingsSection({
  ...computer,
  row: 'projects',
  id: 'projects',
  label: 'Projects',
  words: 'folders repositories git',
  finds: () => {
    const { visible, aliases } = useLists.getState().joined
    const parents = new Set(aliases.values())
    return visible.filter(({ server, id }) => server === 'local' || parents.has(id)).map(({ id, name }) => ({ anchor: `project-${id}`, label: name, words: 'project settings', minor: true }))
  },
  rows: [
    { anchor: 'worktrees', label: 'Worktrees', words: 'folder where path location' },
    { anchor: 'reviews', label: 'Review folder', words: 'pull requests code review where path' },
    { anchor: 'your-worktrees', label: 'Remove worktrees', words: 'your worktrees unused leftover delete free disk space clean up' },
    { anchor: 'cleanup', label: 'Worktree cleanup', words: 'automatic remove delete old merged archived idle disk space' },
    { anchor: 'branch-names', label: 'Branch names', words: 'git branch name prefix' },
    { anchor: 'projects', label: 'Setup script', words: 'project commands run install dependencies new worktree' },
    { anchor: 'archived-projects', label: 'Archived projects', words: 'unarchive restore hidden project', minor: true },
    { anchor: 'projects', label: 'Add a project folder', words: 'open repository new project' },
  ],
  component: part(() => import('./Projects').then((m) => m.Projects)),
})
defineSettingsSection({
  ...computer,
  row: 'agents',
  id: 'subsessions',
  label: 'Subsessions',
  order: 20,
  under: 'Sessions that agents start by themselves',
  words: 'subagents sub agents delegate child parallel spawn',
  rows: [
    { anchor: 'allow', label: 'Let agents start subsessions', words: 'allow turn off disable subagents' },
    { anchor: 'start', label: 'When an agent starts one', words: 'ask first new session same session hand off handoff' },
    { anchor: 'location', label: 'Location', words: 'where to run subsessions in the cloud or on this computer' },
    { anchor: 'other-agents', label: 'Use other agents', words: 'claude start codex' },
    { anchor: 'other-projects', label: 'Use other projects', words: 'another repository' },
    { anchor: 'allowed-agents', label: 'Allowed agents', words: 'which agents may be started claude codex subsessions' },
    { anchor: 'wake-ups', label: 'Wake-ups from finished commands', words: 'wake up limit background commands watch' },
  ],
  component: part(() => import('./Subsessions').then((m) => m.Subsessions)),
})
defineSettingsSection({ ...computer, id: 'hooks', label: 'Hooks', order: 10, under: 'Run a command when something happens in a session', words: 'run a shell command script event before after turn finished', component: part(() => import('./Hooks').then((m) => m.Hooks)) })
defineSettingsSection({ ...computer, id: 'history', label: 'History', order: 40, under: 'Claude Code and Codex conversations on this computer', words: 'conversations other coding agents claude codex resume local', component: part(() => import('./LocalSessions').then((m) => m.LocalSessions)) })
defineSettingsSection({ ...computer, row: 'mcp', id: 'mcp', label: 'MCP servers', words: 'integrations tools model context protocol', rows: [{ anchor: 'servers', label: 'Add an MCP server', words: 'additional custom own servers import tools command url environment variables headers' }], component: part(() => import('./Mcp').then((m) => m.McpServers)) })
defineSettingsSection({
  id: 'privacy',
  label: 'Privacy',
  row: 'privacy',
  order: 10,
  words: 'data devices',
  rows: [
    { anchor: 'show-online', label: "Show when I'm online", words: 'presence online status team' },
    { anchor: 'history', label: 'Show Claude Code and Codex conversations', words: 'conversation history import other agents claude codex sessions resume' },
    { anchor: 'error-reports', label: 'Send crash reports', words: 'diagnostics telemetry bugs crashes sentry privacy' },
    { anchor: 'other-errors', label: 'Send other error reports', words: 'diagnostics telemetry bugs errors sentry privacy' },
    { anchor: 'outside-access', label: 'Let other apps control sessions', words: 'scripts automation cli outside access remote' },
  ],
  component: part(() => import('./Privacy').then((m) => m.Privacy)),
})
