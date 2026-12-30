import { defineCommand } from '@/models/registry'
import { printTarget } from './printCommand'

defineCommand({
  id: 'pdf.print',
  label: 'Print PDF…',
  group: 'Session',
  when: () => !!printTarget(),
  run: () => printTarget()?.print(),
})
