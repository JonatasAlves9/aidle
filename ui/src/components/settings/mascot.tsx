// SPDX-License-Identifier: AGPL-3.0-or-later
import { useEffect, useState } from 'react'
import { desktop as shell, mobile } from '../../api/connection'
import { useStore } from '../../state/ctx'
import { message } from '../../state/format'
import { pet } from '../../state/petBridge'
import { DEFAULT_SHORTCUT } from '../../state/settings'
import { accelerator, describe, refusal } from '../../state/shortcut'
import { NotificationRow } from './pages'
import { Row, Toggle } from './parts'

/** O mascote flutuante é só do app desktop. */
const desktop = shell && !mobile

function ShortcutRow() {
  const { state, actions } = useStore()
  const current = state.settings.petShortcut
  // O atalho só existe com o mascote na tela; desligado não há o que registrar nem validar.
  const on = desktop && state.settings.petShow
  const [recording, setRecording] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)

  /** Só vira preferência o que o sistema aceitar; senão o anterior continua valendo. */
  const choose = (value: string) => {
    setProblem(null)
    pet.setShortcut(value || null).then(
      () => actions.setSettings({ petShortcut: value }),
      (e) => setProblem(`Couldn't register ${describe(value)}, another app may be using it. ${message(e)}`),
    )
  }

  useEffect(() => {
    if (!recording) return
    const onKey = (e: KeyboardEvent) => {
      // Na captura, antes de o Esc das configurações voltar de tela.
      e.preventDefault()
      e.stopPropagation()
      if (e.code === 'Escape' && !e.ctrlKey && !e.altKey && !e.metaKey) return setRecording(false)
      const value = accelerator(e)
      if (!value) return
      const refused = refusal(value)
      if (refused) return setProblem(refused)
      setRecording(false)
      choose(value)
    }
    window.addEventListener('keydown', onKey, true)
    return () => window.removeEventListener('keydown', onKey, true)
  })

  const error = problem ?? (state.shortcutError && `Couldn't register the shortcut. ${state.shortcutError}`)

  return (
    <Row
      title="Shortcut"
      desc="Opens or closes the mini chat from any app. It only works while the mascot is on screen."
      hint={
        <span aria-live="polite">
          {error ? (
            <span className="form-error">{error}</span>
          ) : !on ? (
            desktop && 'Turn on "Show on screen" to use a shortcut.'
          ) : (
            'Some apps share shortcuts without telling the system: if nothing happens, try another one.'
          )}
        </span>
      }
    >
      <div className="srow-inline">
        <button
          className="btn btn--sm mono"
          disabled={!on}
          aria-pressed={recording}
          onClick={() => {
            setProblem(null)
            setRecording(!recording)
          }}
          onBlur={() => setRecording(false)}
        >
          {recording ? 'Press the keys…' : current ? describe(current) : 'None'}
        </button>
        <button
          className="btn btn--sm btn--text"
          disabled={!on || current === DEFAULT_SHORTCUT}
          onClick={() => choose(DEFAULT_SHORTCUT)}
        >
          Default
        </button>
        <button className="btn btn--sm btn--text" disabled={!on || !current} onClick={() => choose('')}>
          Turn off
        </button>
      </div>
    </Row>
  )
}

export function Mascot() {
  const { state, actions } = useStore()
  const [result, setResult] = useState<string | null>(null)
  return (
    <>
      {!desktop && (
        <p className="muted" role="note">
          The floating mascot is only available in the desktop app.
        </p>
      )}
      <Row
        title="Show on screen"
        desc="Your character stays on top of other windows, speaks up when something happens and opens a mini chat. While it's there you also get a menu bar icon and the shortcut, and closing the main window only hides it."
      >
        <Toggle
          label="Show on screen"
          disabled={!desktop}
          checked={desktop && state.settings.petShow}
          onChange={(petShow) => actions.setSettings({ petShow })}
        />
      </Row>
      <Row
        title="Fact of the day"
        desc="Now and then your character says something that happened on this day in history, in a speech bubble, from Wikipedia and in your language. Only the language and today's date are sent, nothing from you or your projects."
      >
        <Toggle
          label="Fact of the day"
          disabled={!desktop}
          checked={desktop && state.settings.petCuriosities}
          onChange={(petCuriosities) => actions.setSettings({ petCuriosities })}
        />
      </Row>
      <NotificationRow />
      <ShortcutRow />
      <Row title="Position" desc="Drag the mascot to move it. This puts it back in the bottom-right corner." hint={result}>
        <button
          className="btn btn--sm"
          disabled={!desktop}
          onClick={() =>
            pet.resetPosition().then(
              () => setResult('Position reset.'),
              (e) => setResult(message(e)),
            )
          }
        >
          Reset position
        </button>
      </Row>
    </>
  )
}
