import type { ArrangedRegistry } from './registry'

// The ids a theme's layout may name (docs/ARRANGEMENT.md). They are an API: renaming or removing one is a new version.

export const ARRANGEMENT_VERSION = 1

export const PUBLIC_IDS: Readonly<Record<ArrangedRegistry, readonly string[]>> = {
  tools: ['changes', 'files', 'browser', 'agents', 'commands', 'artifacts'],
  slots: ['terminal', 'ide', 'ide.session', 'pane', 'share'],
  rail: ['work', 'channels', 'inbox', 'artifacts'],
  commands: [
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
  ],
  menus: ['session.editor', 'session.terminal', 'session.share', 'session.fork', 'session.copy-branch', 'session.remove-worktree', 'session.menu.export'],
}
