import type { Prompt } from '@/models/sessions'

export interface Question {
  /** What the answer goes under: the question's id, or its text when it has none. */
  id: string
  question: string
  /** A short name for its tab. */
  header?: string
  many: boolean
  /** Nobody may see the answer: not on the screen, and not in the session's history. */
  secret: boolean
  options: { label: string; description?: string }[]
}

const text = (value: unknown) => (typeof value === 'string' && value ? value : undefined)

/** The questions of a prompt. They come in the tool's input, which has no type in the protocol. */
export function questionsOf(prompt: Prompt): Question[] {
  const list = prompt.ask?.input.questions
  if (!Array.isArray(list)) return []
  return (list as Record<string, unknown>[]).flatMap((one) => {
    if (typeof one?.question !== 'string') return []
    const options = Array.isArray(one.options) ? (one.options as Record<string, unknown>[]) : []
    return {
      id: text(one.id) ?? one.question,
      question: one.question,
      header: text(one.header),
      many: one.multiSelect === true,
      secret: one.isSecret === true,
      options: options.flatMap(({ label, description }) => (typeof label === 'string' ? { label, description: text(description) } : [])),
    }
  })
}

/** It wants an answer, not a permission. The prompt's own `kind` is not always there yet, so its questions count. */
export const isQuestion = (prompt: Prompt): boolean => prompt.kind === 'question' || questionsOf(prompt).length > 0

export const PRIVATE = 'Private answer submitted'

/** What the session's history keeps of the answers. It never holds a secret one. */
export function receipt(questions: readonly Question[], answers: Record<string, string[]>): string {
  const said = ({ id, secret }: Question) => (secret ? PRIVATE : (answers[id] ?? []).join(', '))
  return questions.length === 1 ? said(questions[0]!) : questions.map((one) => `${one.question}\n${said(one)}`).join('\n\n')
}

/** The first question after `from` without an answer, or the review (`questions.length`). */
export function nextStep(questions: readonly Question[], answers: Record<string, string[]>, from: number): number {
  const at = questions.findIndex(({ id }, index) => index > from && !answers[id]?.length)
  return at < 0 ? questions.length : at
}
