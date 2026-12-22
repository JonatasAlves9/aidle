// SPDX-License-Identifier: AGPL-3.0-or-later
// O catálogo do agente (comandos, skills, agents, MCPs) por workspace, um só para a UI toda.
import { useSyncExternalStore } from 'react'
import { catalogs } from '../api/client'
import type { CatalogDto } from '../api/generated/CatalogDto'
import { message } from './format'

export type CatalogState = {
  data?: CatalogDto
  /** Quando `data` chegou. */
  at: number
  error?: string
  loading: boolean
}

/** O mesmo prazo do daemon. */
const FRESH = 60_000
const EMPTY: CatalogState = { at: 0, loading: false }

const states = new Map<string, CatalogState>()
const loadedAt = new Map<string, number>()
const latest = new Map<string, number>()
const listeners = new Set<() => void>()

const set = (workspace: string, state: CatalogState) => {
  states.set(workspace, state)
  listeners.forEach((l) => l())
}
const subscribe = (listener: () => void) => {
  listeners.add(listener)
  return () => void listeners.delete(listener)
}

/** Quanto esperar para perguntar de novo enquanto servidores MCP conectam. */
const AGAIN = 1_000

function fetchCatalog(workspace: string, refresh: boolean) {
  const now = states.get(workspace) ?? EMPTY
  const request = (latest.get(workspace) ?? 0) + 1
  latest.set(workspace, request)
  set(workspace, { data: now.data, at: now.at, loading: true })
  const current = () => latest.get(workspace) === request
  catalogs.get(workspace, refresh).then(
    (data) => {
      if (!current()) return
      loadedAt.set(workspace, Date.now())
      set(workspace, { data, at: Date.now(), loading: !data.complete })
      if (!data.complete) setTimeout(() => current() && fetchCatalog(workspace, false), AGAIN)
    },
    (e) => current() && set(workspace, { data: now.data, at: now.at, error: message(e), loading: false }),
  )
}

/** Busca se estiver velho; `refresh` busca sempre. O que já está na tela fica até a resposta. */
export function loadCatalog(workspace: string, refresh = false) {
  const now = states.get(workspace) ?? EMPTY
  if (!refresh && (now.loading || Date.now() - (loadedAt.get(workspace) ?? 0) < FRESH)) return
  fetchCatalog(workspace, refresh)
}

/** Depois de mudar um servidor MCP, o que se sabe de todos os workspaces ficou velho. */
export function reloadCatalog(workspace: string) {
  loadedAt.clear()
  loadCatalog(workspace, true)
}

export const useCatalog = (workspace: string) =>
  useSyncExternalStore(subscribe, () => states.get(workspace) ?? EMPTY)
