// SPDX-License-Identifier: AGPL-3.0-or-later
// Leitura e aprovação do `aidle.json` de um workspace.
import { useCallback, useEffect, useState } from 'react'
import { terminals } from '../api/client'
import type { RepoConfigDto } from '../api/generated/RepoConfigDto'
import { message } from './format'

/** `refresh` muda quando vale a pena reler: o arquivo pode ter sido editado no worktree. */
export function useRepoConfig(workspaceId: string, refresh: unknown) {
  const [config, setConfig] = useState<RepoConfigDto | null>(null)
  const [error, setError] = useState<string | null>(null)
  const reload = useCallback(
    () => terminals.config(workspaceId).then(setConfig, (e) => setError(message(e))),
    [workspaceId],
  )
  useEffect(() => void reload(), [reload, refresh])
  const trust = (content: string, then?: () => void) => {
    setError(null)
    terminals.trustConfig(workspaceId, content).then(
      (c) => {
        setConfig(c)
        then?.()
      },
      (e) => {
        setError(message(e))
        void reload()
      },
    )
  }
  return { config, error, trust }
}

export const needsApproval = (c: RepoConfigDto | null): c is RepoConfigDto & { file: string } =>
  !!c && c.file !== null && !c.trusted && !c.error
