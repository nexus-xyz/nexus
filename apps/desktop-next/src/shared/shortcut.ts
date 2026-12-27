// A shortcut that works in every app, as Electron writes it.

/** `Alt+Space`, `CommandOrControl+Shift+J`: modifiers and one key. */
export const isShortcut = (value: unknown): value is string =>
  typeof value === 'string' && /^((CommandOrControl|Control|Command|Alt|Shift|Super)\+){1,3}([A-Z0-9]|F([1-9]|1\d|2[0-4])|Space|Enter|Up|Down|Left|Right|Home|End|PageUp|PageDown|[`\-=[\];',./\\])$/.test(value)
