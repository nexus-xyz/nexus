/** Part of a day's work: what a long session is made of. */
export function work(out, shift, steps) {
  for (let step = 1; step <= steps; step++) {
    const id = `${process.pid}-${shift}-${step}`
    const say = (content) => out({ type: 'assistant', parent_tool_use_id: null, session_id: 'long', message: { id: `m_${id}_${content[0].type}`, type: 'message', role: 'assistant', model: 'claude-fake-1', content } })
    say([{ type: 'text', text: `Shift ${shift}, step ${step}: I check the **oven** in \`src/oven.ts\` before the next batch.\n\n- heat stays at 220\n- note marker-${shift}-${step}` }])
    say([{ type: 'tool_use', id: `toolu_${id}`, name: 'Bash', input: { command: `echo shift ${shift} step ${step}`, description: 'Check the oven' } }])
    out({ type: 'user', parent_tool_use_id: null, message: { role: 'user', content: [{ type: 'tool_result', tool_use_id: `toolu_${id}`, content: Array.from({ length: 30 }, (_, at) => `line ${at} of the output of step ${step}`).join('\n') }] } })
  }
}
