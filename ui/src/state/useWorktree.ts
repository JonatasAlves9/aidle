// SPDX-License-Identifier: AGPL-3.0-or-later
import { useCallback, useEffect, useState } from 'react'
import { message } from './format'
import { useStore } from './ctx'
import { sessionsOf } from './derive'

/**
 * Muda quando o agente pode ter mexido no worktree: uma ferramenta terminou ou um turno mudou
 * de estado. Voltar para a janela também conta (o usuário pode ter editado por fora).
 */
export function useWorktreeVersion(workspaceId: string): [string, () => void, number] {
  const { state } = useStore()
  const [manual, setManual] = useState(0)
  const refresh = useCallback(() => setManual((n) => n + 1), [])
  useEffect(() => {
    window.addEventListener('focus', refresh)
    return () => window.removeEventListener('focus', refresh)
  }, [refresh])
  const agent = sessionsOf(workspaceId, state.sessions)
    .map((s) => `${s.state}:${state.events[s.id]?.filter((e) => e.type === 'tool_result').length ?? 0}`)
    .join()
  // O Continue troca a branch do worktree.
  const branch = state.workspaces.find((w) => w.id === workspaceId)?.branch
  return [`${agent}/${manual}/${state.connection}/${branch}`, refresh, manual]
}

export type Loaded<T> = { data: T | undefined; error: string | undefined }

/** Busca de novo quando `version` muda, sem apagar o que já está na tela. */
export function useLoad<T>(key: string, version: string, load: () => Promise<T>): Loaded<T> {
  const [result, setResult] = useState<{ key: string } & Loaded<T>>({ key, data: undefined, error: undefined })
  useEffect(() => {
    let alive = true
    load().then(
      (data) => alive && setResult({ key, data, error: undefined }),
      (e) => alive && setResult({ key, data: undefined, error: message(e) }),
    )
    return () => {
      alive = false
    }
    // `load` é recriada a cada render; `key` e `version` dizem quando ela vale de novo.
  }, [key, version]) // oxlint-disable-line react-hooks/exhaustive-deps
  return result.key === key ? result : { data: undefined, error: undefined }
}
