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
const SHOWN_MS = 30_000
/** De quanto em quanto tempo o personagem volta com outra. */
const EVERY_MS = 20 * 60_000
/** Espera depois de a janela abrir, para não competir com o que o usuário está vendo. */
const FIRST_MS = 5_000

/** A curiosidade como fala do personagem: aparece um pouco, some e volta com outra. */
export function useTip(enabled: boolean, online: boolean) {
  const { current, next, count } = useCuriosity(enabled, online)
  const [visible, setVisible] = useState(false)
  const ready = useRef(false)
  useEffect(() => {
    ready.current = !!current
  }, [current])

  // Só quando a lista chega: depois quem chama é o intervalo.
  const has = !!current
  useEffect(() => {
    if (!enabled || !has) return
    const first = window.setTimeout(() => setVisible(true), FIRST_MS)
    return () => window.clearTimeout(first)
  }, [enabled, has, count])

  useEffect(() => {
    if (!enabled) return
    const every = window.setInterval(() => {
      if (!ready.current) return
      next()
      setVisible(true)
    }, EVERY_MS)
    return () => window.clearInterval(every)
  }, [enabled, next])

  useEffect(() => {
    if (!visible) return
    const hide = window.setTimeout(() => setVisible(false), SHOWN_MS)
    return () => window.clearTimeout(hide)
  }, [visible, current])

  return {
    item: current,
    more: count > 1,
    visible: enabled && visible && !!current,
    next,
    hide: () => setVisible(false),
  }
}
