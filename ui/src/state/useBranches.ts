// SPDX-License-Identifier: AGPL-3.0-or-later
import { useEffect, useState } from 'react'
import { api } from '../api/client'

/** Branches do repositório para um `<select>`; `current` entra na lista mesmo antes de chegar. */
export function useBranches(repoId: string, current: string): string[] {
  const [list, setList] = useState<{ repo: string; names: string[] }>({ repo: '', names: [] })
  useEffect(() => {
    if (!repoId) return
    let alive = true
    api.branches(repoId).then(
      (names) => alive && setList({ repo: repoId, names }),
      () => {}, // sem a lista, sobra a branch atual
    )
    return () => {
      alive = false
    }
  }, [repoId])
  const names = list.repo === repoId ? list.names : []
  return !current || names.includes(current) ? names : [current, ...names]
}
