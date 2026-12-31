// SPDX-License-Identifier: AGPL-3.0-or-later
// O fato do dia do mascote: vem do daemon (Wikipedia), numa ordem embaralhada. Sem fonte, sem
// caixa: nunca há texto de enchimento no lugar.
import { useCallback, useEffect, useRef, useState } from 'react'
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

/** Quanto a curiosidade fica no balão. */
const SHOWN_MS = 25_000
/** De quanto em quanto tempo o personagem volta com outra (conta do início de uma ao início da próxima). */
const EVERY_MS = 4 * 60_000
/** Espera depois de a janela abrir, para não competir com o que o usuário está vendo. */
const FIRST_MS = 5_000
/** A saída do balão: a janela só encolhe depois dela. */
const LEAVE_MS = 260

/** A curiosidade como fala do personagem: aparece, fica um pouco, some e volta com outra. */
export function useTip(enabled: boolean, online: boolean) {
  const { current, next, count } = useCuriosity(enabled, online)
  const [phase, setPhase] = useState<'hidden' | 'shown' | 'leaving'>('hidden')
  const ready = useRef(false)
  useEffect(() => {
    ready.current = !!current
  }, [current])

  // Só quando a lista chega: depois quem chama é o intervalo.
  const has = !!current
  useEffect(() => {
    if (!enabled || !has) return
    const first = window.setTimeout(() => setPhase('shown'), FIRST_MS)
    return () => window.clearTimeout(first)
  }, [enabled, has, count])

  useEffect(() => {
    if (!enabled) return
    const every = window.setInterval(() => {
      if (!ready.current) return
      next()
      setPhase('shown')
    }, EVERY_MS)
    return () => window.clearInterval(every)
  }, [enabled, next])

  useEffect(() => {
    if (phase === 'shown') {
      const timer = window.setTimeout(() => setPhase('leaving'), SHOWN_MS)
      return () => window.clearTimeout(timer)
    }
    if (phase === 'leaving') {
      const timer = window.setTimeout(() => setPhase('hidden'), LEAVE_MS)
      return () => window.clearTimeout(timer)
    }
  }, [phase, current])

  const on = enabled && !!current
  return {
    item: current,
    more: count > 1,
    visible: on && phase !== 'hidden',
    leaving: phase === 'leaving',
    next,
    hide: () => setPhase((p) => (p === 'shown' ? 'leaving' : p)),
  }
}
