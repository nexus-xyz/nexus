import { app, Menu, type MenuItemConstructorOptions } from 'electron'

// The app menu. Commands the window handles are sent as `app.menu` events. Their shortcuts are handled by the
// window's keymap (src/renderer/src/app/keymap.ts, from each feature's register.ts), so the accelerators here are shown
// but not registered (registerAccelerator: false), and a key press runs its action once.

export interface MenuActions {
  newWindow(): void
  /** Runs a command of the page, in the front window or a new one. */
  command(id: string): void
  /** "Restore default interface" in every window, as `app.restoreDefaultInterface` does from a page. */
  restoreInterface(): void
  updates(): void
  record(): void
  stopRecording(): void
  recordStart(): void
}

export function buildMenu({ newWindow, command, restoreInterface, updates, record, stopRecording, recordStart }: MenuActions) {
  const mac = process.platform === 'darwin'
  const cmd = (label: string, id: string, accelerator?: string): MenuItemConstructorOptions => ({ label, accelerator, registerAccelerator: false, click: () => command(id) })
  const about: MenuItemConstructorOptions[] = [{ role: 'about', label: 'About Nexus' }, { label: 'Check for Updates…', click: updates }]
  const template: MenuItemConstructorOptions[] = [
    ...(mac
      ? [
          {
            label: app.name,
            submenu: [
              ...about,
              { type: 'separator' },
              cmd('Settings…', 'settings.open', 'Cmd+,'),
              { type: 'separator' },
              { role: 'services' },
              { type: 'separator' },
              { role: 'hide', label: 'Hide Nexus' },
              { role: 'hideOthers' },
              { role: 'unhide' },
              { type: 'separator' },
              { role: 'quit', label: 'Quit Nexus' },
            ],
          } satisfies MenuItemConstructorOptions,
        ]
      : []),
    {
      label: 'File',
      submenu: [
        cmd('New Session', 'session.new', 'CmdOrCtrl+N'),
        // The page has this shortcut too, for Linux and Windows. A Mac also needs it with no window open.
        { label: 'New Window', accelerator: 'CmdOrCtrl+Shift+N', registerAccelerator: mac, click: newWindow },
        ...(mac ? [] : ([{ type: 'separator' }, cmd('Settings…', 'settings.open', 'Ctrl+,')] satisfies MenuItemConstructorOptions[])),
        { type: 'separator' },
        { role: 'close' },
        ...(mac ? [] : ([{ role: 'quit', label: 'Quit Nexus', accelerator: 'Ctrl+Q' }] satisfies MenuItemConstructorOptions[])),
      ],
    },
    { role: 'editMenu' },
    {
      label: 'View',
      submenu: [
        cmd('Toggle Sidebar', 'sidebar.toggle', 'CmdOrCtrl+B'),
        cmd('Search', 'palette.open', 'CmdOrCtrl+K'),
        { type: 'separator' },
        cmd('IDE', 'ide.toggle'),
        cmd('Terminal', 'terminal.toggle', 'Ctrl+`'),
        cmd('Reset Layout', 'layout.reset'),
        // No theme reaches this menu: the way back when the page looks wrong (docs/ARRANGEMENT.md).
        { label: 'Restore Default Interface', click: restoreInterface },
        { type: 'separator' },
        cmd('Back', 'nav.back', 'CmdOrCtrl+['),
        cmd('Forward', 'nav.forward', 'CmdOrCtrl+]'),
        { type: 'separator' },
        // Text size is the app's own zoom (Settings › Appearance), not Chromium page zoom.
        cmd('Larger Text', 'zoom.in', 'CmdOrCtrl+='),
        cmd('Smaller Text', 'zoom.out', 'CmdOrCtrl+-'),
        cmd('Normal Size', 'zoom.reset', 'CmdOrCtrl+0'),
        { type: 'separator' },
        { role: 'togglefullscreen' },
        ...(app.isPackaged ? [] : ([cmd('Component Gallery', 'gallery.open'), { role: 'reload' }, { role: 'toggleDevTools' }] satisfies MenuItemConstructorOptions[])),
      ],
    },
    { role: 'windowMenu' },
    {
      role: 'help',
      submenu: [
        cmd('Keyboard Shortcuts', 'shortcuts.open'),
        cmd('Send Feedback…', 'feedback.open'),
        { type: 'separator' },
        { id: 'record', label: 'Record Performance', click: record },
        { id: 'record-stop', label: 'Stop Recording', visible: false, click: stopRecording },
        { label: 'Record How Nexus Starts…', click: recordStart },
        ...(mac ? [] : ([{ type: 'separator' }, ...about] satisfies MenuItemConstructorOptions[])),
      ],
    },
  ]
  return Menu.buildFromTemplate(template)
}
