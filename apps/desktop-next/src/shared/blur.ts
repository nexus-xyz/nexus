/**
 * Whether the system blurs what is behind a window of this app: macOS, and Windows 11 from 22H2. Electron has no way to
 * ask a Linux desktop for it, and there a see-through window would show a sharp desktop under the text.
 */
export function canBlur(platform: string, version: string): boolean {
  if (platform === 'darwin') return true
  return platform === 'win32' && Number(version.split('.')[2]) >= 22621
}
