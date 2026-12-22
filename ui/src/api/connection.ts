// SPDX-License-Identifier: AGPL-3.0-or-later
// Onde está o daemon. No navegador é o proxy `/api` do Vite, que põe o token. No app desktop
// o shell sobe o daemon se preciso e entrega o endereço e o token (comando `connect`).
import { invoke, isTauri } from '@tauri-apps/api/core'

export const desktop = isTauri()

let base = '/api'
let token: string | undefined

/** O app foi atualizado, mas o daemon no ar ainda é o anterior. Muda só ao (re)conectar. */
export let daemonOutdated = false

export async function connectDaemon(): Promise<void> {
  if (!desktop) return
  const daemon = await invoke<{ url: string; token: string; outdated: boolean }>('connect')
  base = daemon.url
  token = daemon.token
  daemonOutdated = daemon.outdated
}

export const httpUrl = (path: string) => `${base}${path}`

export const authHeaders = (): Record<string, string> => (token ? { authorization: `Bearer ${token}` } : {})

/** Um WebSocket não manda cabeçalhos: no app o token vai na URL. */
export function socketUrl(path: string): string {
  const url = new URL(httpUrl(path), window.location.href)
  url.protocol = url.protocol === 'https:' ? 'wss:' : 'ws:'
  if (token) url.searchParams.set('token', token)
  return url.toString()
}
