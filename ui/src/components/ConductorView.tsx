// SPDX-License-Identifier: AGPL-3.0-or-later
// A tela do conductor: uma barra de título e a conversa única dele.
import { useCallback, useEffect, useState } from 'react'
import { useStore } from '../state/ctx'
import { message } from '../state/format'
import { ChatPane } from './ChatPane'
import { NavControls, TitleBar } from './TitleBar'

export function ConductorView() {
  const { state, actions } = useStore()
  const { conductor, connection } = state
  const [error, setError] = useState<string | null>(null)
  const open = useCallback(
    () =>
      actions.openConductor().then(
        () => setError(null),
        (e) => setError(message(e)),
      ),
    [actions],
  )
  // Ao abrir e ao reconectar: a conversa pode ter sido recriada.
  useEffect(() => {
    if (connection === 'online') void open()
  }, [connection, open])
  const session = conductor ? state.sessions[conductor.sessionId] : undefined

  return (
    <div className="ws-main conductor">
      <header className="ws-head">
        <TitleBar>
          {!state.panels.left && <NavControls />}
          <h1 className="ws-title">{conductor?.name ?? 'Conductor'}</h1>
        </TitleBar>
      </header>
      {conductor && session ? (
        <section className="chat-pane" aria-label="Chat">
          <ChatPane workspace={conductor.workspace} session={session} conductor={conductor.name} />
        </section>
      ) : (
        <div className="canvas">
          {error ? (
            <>
              <p className="form-error" role="alert">
                {error}
              </p>
              <button className="btn" style={{ marginTop: 12 }} onClick={() => void open()}>
                Try again
              </button>
            </>
          ) : (
            <p className="muted">Opening the conversation…</p>
          )}
        </div>
      )}
    </div>
  )
}
