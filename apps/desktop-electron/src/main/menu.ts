import { app, Menu, type MenuItemConstructorOptions } from 'electron'

/** Menu actions the focused window handles itself (sent on the `menu` channel). */
export type MenuChannel = 'new-session' | 'toggle-sidebar' | 'search' | 'settings' | 'zoom-in' | 'zoom-out' | 'zoom-reset'

export function buildMenu(opts: { newWindow: () => void; send: (channel: MenuChannel) => void }) {
  const mac = process.platform === 'darwin'
  const template: MenuItemConstructorOptions[] = [
    ...(mac
      ? [
          {
            label: app.name,
            submenu: [
              { role: 'about' },
              { type: 'separator' },
              { label: 'Settings…', accelerator: 'Cmd+,', click: () => opts.send('settings') },
              { type: 'separator' },
              { role: 'services' },
              { type: 'separator' },
              { role: 'hide' },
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
        { label: 'New Session', accelerator: 'CmdOrCtrl+N', click: () => opts.send('new-session') },
        { label: 'New Window', accelerator: 'CmdOrCtrl+Shift+N', click: () => opts.newWindow() },
        { type: 'separator' },
        mac ? { role: 'close' } : { role: 'quit' },
      ],
    },
    { role: 'editMenu' },
    {
      label: 'View',
      submenu: [
        { label: 'Toggle Sidebar', accelerator: 'CmdOrCtrl+B', click: () => opts.send('toggle-sidebar') },
        { label: 'Search Sessions', accelerator: 'CmdOrCtrl+K', click: () => opts.send('search') },
        { type: 'separator' },
        // Text size is the app's own zoom (Settings › Appearance in GPUI), not Chromium page zoom.
        { label: 'Larger Text', accelerator: 'CmdOrCtrl+=', click: () => opts.send('zoom-in') },
        { label: 'Smaller Text', accelerator: 'CmdOrCtrl+-', click: () => opts.send('zoom-out') },
        { label: 'Normal Size', accelerator: 'CmdOrCtrl+0', click: () => opts.send('zoom-reset') },
        { type: 'separator' },
        { role: 'togglefullscreen' },
        ...(app.isPackaged ? [] : ([{ role: 'reload' }, { role: 'toggleDevTools' }] satisfies MenuItemConstructorOptions[])),
      ],
    },
    { role: 'windowMenu' },
  ]
  return Menu.buildFromTemplate(template)
}
