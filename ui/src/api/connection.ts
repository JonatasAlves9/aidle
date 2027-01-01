// SPDX-License-Identifier: AGPL-3.0-or-later
// Onde está o daemon. No navegador é o proxy `/api` do Vite, que põe o token. No app desktop
// o shell sobe o daemon se preciso e entrega o endereço e o token (comando `connect`).
import { invoke, isTauri } from '@tauri-apps/api/core'

export const desktop = isTauri()

/** A UI com cara de celular: no app do celular, ou no navegador com `?mobile` (para desenvolver). */
export const mobileUi = (desktop && /Android|iPhone|iPad/.test(navigator.userAgent)) || new URLSearchParams(window.location.search).has('mobile')

/** O app do celular: o mesmo shell Tauri, mas o daemon está em outro computador. */
export const mobile = desktop && /Android|iPhone|iPad/.test(navigator.userAgent)

let base = '/api'
let token: string | undefined

/** O app foi atualizado, mas o daemon no ar ainda é o anterior. Muda só ao (re)conectar. */
export let daemonOutdated = false

/** Um computador pareado: os endereços em que ele atende (rede local e Tailscale) e o nosso token. */
export type PairedComputer = { urls: string[]; token: string; name: string }

const PAIRED_KEY = 'aidle.paired'

/** Ainda não há computador pareado neste celular. */
export class NotPairedError extends Error {
  constructor() {
    super('This phone is not paired with a computer yet.')
  }
}

export function pairedComputer(): PairedComputer | null {
  try {
    const raw = localStorage.getItem(PAIRED_KEY)
    return raw ? (JSON.parse(raw) as PairedComputer) : null
  } catch {
    return null
  }
}

export const forgetComputer = () => localStorage.removeItem(PAIRED_KEY)

/** Quanto esperar um endereço antes de tentar o próximo. */
const REACH_MS = 3500

/** `true` se o daemon responde nesse endereço. */
async function reachable(url: string): Promise<boolean> {
  try {
    const res = await fetch(`${url}/health`, { signal: AbortSignal.timeout(REACH_MS) })
    return res.ok
  } catch {
    return false
  }
}

/** O primeiro endereço que responde. Em casa a rede local ganha; fora, cai no Tailscale. */
async function firstReachable(urls: string[]): Promise<string | undefined> {
  const found = await Promise.all(urls.map(async (u) => ((await reachable(u)) ? u : undefined)))
  return found.find(Boolean)
}

export type PairingPayload = { urls: string[]; code: string }

/** Lê o conteúdo do QR do desktop, ou o endereço e o código digitados. */
export function parsePayload(text: string): PairingPayload | null {
  try {
    const v = JSON.parse(text) as Partial<PairingPayload>
    if (Array.isArray(v.urls) && v.urls.length && typeof v.code === 'string') return { urls: v.urls.map(String), code: v.code }
  } catch {
    // não é JSON: vale como está
  }
  return null
}

/** Troca o código do QR por um token próprio e guarda o computador. */
export async function pairWith({ urls, code }: PairingPayload, deviceName: string): Promise<void> {
  const url = await firstReachable(urls)
  if (!url) throw new Error("Can't reach your computer. Is Aidle open, and is this phone on the same network or on Tailscale?")
  let res: Response
  try {
    res = await fetch(`${url}/pair`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ code, name: deviceName }),
    })
  } catch {
    throw new Error("Can't reach your computer.")
  }
  if (!res.ok) throw new Error('That code did not work. It may have expired: make a new QR on your computer.')
  const { token } = (await res.json()) as { token: string }
  localStorage.setItem(PAIRED_KEY, JSON.stringify({ urls, token, name: new URL(url).hostname } satisfies PairedComputer))
}

async function connectPaired(): Promise<void> {
  const computer = pairedComputer()
  if (!computer) throw new NotPairedError()
  const url = await firstReachable(computer.urls)
  if (!url) throw new Error("Can't reach your computer. Check that Aidle is open and that Tailscale is on, then try again.")
  base = url
  token = computer.token
}

export async function connectDaemon(): Promise<void> {
  if (!desktop) return
  if (mobile) return connectPaired()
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
