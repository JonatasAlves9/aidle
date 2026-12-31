// SPDX-License-Identifier: AGPL-3.0-or-later
// O fato do dia do mascote: vem do daemon (Wikipedia), numa ordem embaralhada. Sem fonte, sem
// caixa: nunca há texto de enchimento no lugar.
import { useCallback, useEffect, useState } from 'react'
import { api } from '../api/client'
import type { CuriosityDto } from '../api/generated/CuriosityDto'

/** Idiomas em que o daemon sabe buscar. */
const LANGS = ['en', 'pt', 'es', 'fr', 'de', 'it']

export function uiLanguage(): string {
  const lang = navigator.language.slice(0, 2).toLowerCase()
  return LANGS.includes(lang) ? lang : 'en'
}

function shuffled<T>(items: T[]): T[] {
  const out = items.slice()
  for (let i = out.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1))
    ;[out[i], out[j]] = [out[j], out[i]]
  }
  return out
}

/** A curiosidade da vez e como pedir outra; `null` enquanto não há nenhuma. */
export function useCuriosity(enabled: boolean, online: boolean) {
  const [items, setItems] = useState<CuriosityDto[]>([])
  const [at, setAt] = useState(0)

  useEffect(() => {
    if (!enabled || !online) return
    let stale = false
    const now = new Date()
    api.curiosities(uiLanguage(), now.getMonth() + 1, now.getDate()).then(
      (list) => {
        if (stale) return
        setItems(shuffled(list))
        setAt(0)
      },
      () => !stale && setItems([]),
    )
    return () => {
      stale = true
    }
  }, [enabled, online])

  const next = useCallback(() => setAt((n) => n + 1), [])
  const current = enabled && items.length ? items[at % items.length] : null
  return { current, next, count: items.length }
}
