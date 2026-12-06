import { useEffect, useState } from 'react'

type Health = { status: string; version: string }
type State =
  | { kind: 'loading' }
  | { kind: 'ok'; health: Health }
  | { kind: 'error'; message: string }

export default function App() {
  const [state, setState] = useState<State>({ kind: 'loading' })

  useEffect(() => {
    const controller = new AbortController()
    fetch('/api/health', { signal: controller.signal })
      .then((res) => {
        if (!res.ok) throw new Error(`HTTP ${res.status}`)
        return res.json() as Promise<Health>
      })
      .then((health) => setState({ kind: 'ok', health }))
      .catch((err: unknown) => {
        if (controller.signal.aborted) return
        setState({ kind: 'error', message: String(err) })
      })
    return () => controller.abort()
  }, [])

  return (
    <main>
      <h1>Aidle</h1>
      {state.kind === 'loading' && <p>Conectando ao daemon…</p>}
      {state.kind === 'ok' && (
        <p>
          Daemon conectado (v{state.health.version}, {state.health.status}).
        </p>
      )}
      {state.kind === 'error' && (
        <p role="alert">Não foi possível falar com o daemon: {state.message}</p>
      )}
    </main>
  )
}
