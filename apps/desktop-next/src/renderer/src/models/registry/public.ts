import type { ArrangedRegistry } from './registry'

// The ids a theme's layout may name, as `<registry>:<id>` (docs/ARRANGEMENT.md). They are an API: renaming or removing
// one is a new version.

export const ARRANGEMENT_VERSION = 1

const all = (registry: ArrangedRegistry, ids: readonly string[]) => ids.map((id) => `${registry}:${id}`)

export const PUBLIC_IDS: readonly string[] = [
  ...all('tool', ['changes', 'files', 'browser', 'agents', 'commands', 'artifacts']),
  ...all('slot', ['terminal', 'ide', 'ide.session', 'pane', 'share']),
  ...all('rail', ['work', 'channels', 'inbox', 'artifacts']),
  ...all('command', [
    'session.new',
    'changes.toggle',
    'files.find',
    'browser.toggle',
    'terminal.toggle',
    'terminal.new',
    'terminal.split',
    'terminal.maximize',
    'ide.toggle',
    'ide.session',
    'artifacts.toggle',
    'pane.toggle',
    'bot.new',
    'nexus.open',
    'library.open',
    'issues.open',
    'inbox.open',
    'schedule.new',
    'project.new',
    'project.open',
    'session.share',
    'session.side-chat',
    'voice.start',
    'dictation.toggle',
    'settings.open',
    'interface.restore',
  ]),
  ...all('menu', ['session.editor', 'session.terminal', 'session.share', 'session.fork', 'session.copy-branch', 'session.remove-worktree', 'session.menu.export']),
]
