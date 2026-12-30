import { defineSettingsSection, part } from '@/models/registry'

defineSettingsSection({ id: 'models', label: 'Catalog', row: 'models', wide: true, account: true, order: 12, words: 'models list price cost context window compare maker claude gpt gemini opus sonnet', component: part(() => import('./Models').then((m) => m.Models)) })
defineSettingsSection({ id: 'model-providers', label: 'Provider prices', row: 'models', wide: true, account: true, order: 13, words: 'providers who serves each model what they charge cache read write web search price anthropic openai google baseten', component: part(() => import('./Providers').then((m) => m.Providers)) })
