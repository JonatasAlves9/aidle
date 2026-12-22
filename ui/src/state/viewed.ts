// SPDX-License-Identifier: AGPL-3.0-or-later
// Os arquivos de Changes que o usuário já conferiu. A marca vale para aquela versão do arquivo:
// se ele mudar, volta a ficar por ver.
import { useState } from 'react'
import type { ChangeDto } from '../api/generated/ChangeDto'

const signature = (c: ChangeDto) => `${c.status}:${c.additions}:${c.deletions}:${c.stamp ?? ''}`

export function useViewed(workspaceId: string) {
  const key = `aidle-viewed:${workspaceId}`
  const [marks, setMarks] = useState<Record<string, string>>(() => {
    try {
      return JSON.parse(localStorage.getItem(key) ?? '{}') as Record<string, string>
    } catch {
      return {}
    }
  })
  return {
    isViewed: (c: ChangeDto) => marks[c.path] === signature(c),
    setViewed: (c: ChangeDto, viewed: boolean) => {
      const next = { ...marks }
      if (viewed) next[c.path] = signature(c)
      else delete next[c.path]
      setMarks(next)
      try {
        localStorage.setItem(key, JSON.stringify(next))
      } catch {
        /* vale só enquanto o painel está aberto */
      }
    },
  }
}
