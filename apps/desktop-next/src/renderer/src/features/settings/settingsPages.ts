import { defineSettingsSection } from '@/models/registry'

// A page that is only the rows of what opens from it.
const Rows = () => null
defineSettingsSection({ id: 'advanced', label: 'Advanced', row: 'advanced', words: 'developer', component: Rows })
