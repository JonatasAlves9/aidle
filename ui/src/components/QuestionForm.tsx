// SPDX-License-Identifier: AGPL-3.0-or-later
import { useState } from 'react'

export type Question = {
  question: string
  header?: string
  multiSelect?: boolean
  options?: { label: string; description?: string }[]
}

type Answer = { picked: string[]; other: string }
const empty: Answer = { picked: [], other: '' }

const textOf = (a: Answer) => [...a.picked, a.other.trim()].filter(Boolean).join(', ')

/** As perguntas do agente: opções, mais um campo livre para responder outra coisa. */
export function QuestionForm({
  id,
  questions,
  busy,
  onAnswer,
  onDismiss,
}: {
  id: string
  questions: Question[]
  busy: boolean
  onAnswer: (answers: Record<string, string>) => void
  onDismiss: () => void
}) {
  const [answers, setAnswers] = useState<Answer[]>(() => questions.map(() => empty))
  const complete = answers.every((a) => textOf(a))
  const set = (i: number, a: Answer) => setAnswers((all) => all.map((old, j) => (j === i ? a : old)))
  const submit = () => {
    if (complete && !busy)
      onAnswer(Object.fromEntries(questions.map((q, i) => [q.question, textOf(answers[i])])))
  }

  return (
    <>
      {questions.map((q, i) => {
        const a = answers[i]
        return (
          <fieldset key={q.question} className="question">
            <legend>{q.question}</legend>
            {q.options?.map((o) => (
              <label key={o.label}>
                <input
                  type={q.multiSelect ? 'checkbox' : 'radio'}
                  name={`${id}-${i}`}
                  checked={a.picked.includes(o.label)}
                  onChange={(e) => {
                    if (!q.multiSelect) set(i, { picked: [o.label], other: '' })
                    else
                      set(i, {
                        ...a,
                        picked: e.target.checked ? [...a.picked, o.label] : a.picked.filter((p) => p !== o.label),
                      })
                  }}
                />
                <span>
                  {o.label}
                  {o.description && <small>{o.description}</small>}
                </span>
              </label>
            ))}
            <input
              className="question-other"
              aria-label={`Other answer to: ${q.question}`}
              placeholder="Something else…"
              value={a.other}
              onChange={(e) => set(i, { picked: q.multiSelect ? a.picked : [], other: e.target.value })}
              onKeyDown={(e) => e.key === 'Enter' && submit()}
            />
          </fieldset>
        )
      })}
      <div className="perm-actions">
        <button className="btn btn--primary" disabled={!complete || busy} onClick={submit}>
          Answer
        </button>
        <button className="btn btn--text" disabled={busy} onClick={onDismiss}>
          Dismiss and reply in chat
        </button>
      </div>
    </>
  )
}
