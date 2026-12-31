// SPDX-License-Identifier: AGPL-3.0-or-later
// Os personagens do daemon: a lista e os documentos. Busca de novo a cada `characters.changed`.
import { useEffect, useState } from 'react'
import { characters as daemon } from '../api/client'
import type { CharacterDocument } from '../api/generated/CharacterDocument'
import type { CharacterSummaryDto } from '../api/generated/CharacterSummaryDto'
import { useStore } from './ctx'
import { message } from './format'

export type Characters = {
  list: CharacterSummaryDto[]
  docs: Record<string, CharacterDocument>
}

export function useCharacters(): { data: Characters | null; error: string | null } {
  const { state } = useStore()
  const { charactersRev, connection } = state
  const [data, setData] = useState<Characters | null>(null)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    let stale = false
    const load = async () => {
      const list = await daemon.list()
      // Um que sumiu entre a lista e a busca fica de fora; a próxima mensagem acerta a lista.
      const docs = await Promise.allSettled(list.map((c) => daemon.get(c.id)))
      if (stale) return
      const found = docs.flatMap((d) => (d.status === 'fulfilled' ? [d.value] : []))
      setData({
        list: list.filter((c) => found.some((d) => d.id === c.id)),
        docs: Object.fromEntries(found.map((d) => [d.id, d])),
      })
      setError(null)
    }
    load().catch((e) => {
      if (!stale) setError(message(e))
    })
    return () => {
      stale = true
    }
  }, [charactersRev, connection])

  return { data, error }
}
