import { defineSettingsSection, part } from '@/models/registry'
import { platform } from '@/services/platform'

const mine = { row: 'skills', account: true } as const
const org = { row: 'skill-library', account: true } as const
defineSettingsSection({ ...mine, id: 'skills', label: 'Skills', order: 10, words: 'skill.md publish promotion library', component: part(() => import('./Skills').then((m) => m.Skills)) })
defineSettingsSection({ ...org, id: 'skill-library', label: 'Library', order: 12, words: 'skill library approved team organization skills', component: part(() => import('./Skills').then((m) => m.SkillLibrary)) })
defineSettingsSection({ ...org, id: 'skill-requests', label: 'Requests', order: 13, words: 'approve promotion requests skills', component: part(() => import('./Skills').then((m) => m.PromotionRequests)) })
defineSettingsSection({ ...mine, id: 'bring-setup', visible: () => platform().has.localEngine, label: 'Import settings', order: 15, under: 'Skills, instructions and MCP servers from Claude Code, Cursor or Codex', words: 'bring your setup claude code cursor codex skills instructions mcp servers import migrate', component: part(() => import('./BringSetup').then((m) => m.BringSetup)) })
defineSettingsSection({ ...mine, id: 'catalog', label: 'Browse', order: 11, under: 'Skills and setups that others published', words: 'setups mcp themes bots install explore', rows: [{ anchor: 'mcp', label: 'MCP server catalog', words: 'browse find install add mcp servers integrations tools directory registry marketplace' }], component: part(() => import('./Browse').then((m) => m.Browse)) })

defineSettingsSection({ ...mine, id: 'installed', label: 'Installed', order: 16, under: 'What you added from the catalog', words: 'setups plugins themes added catalog update remove', component: part(() => import('./Installed').then((m) => m.Installed)) })
