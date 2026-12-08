// SPDX-License-Identifier: AGPL-3.0-or-later
// O que o campo de mensagem mostra de uso, tirado dos eventos `usage` gravados.
import type { CatalogDto } from '../api/generated/CatalogDto'
import type { SessionEventDto } from '../api/generated/SessionEventDto'
import type { Progress } from './server'

type Limits = { fiveHour: number | null; sevenDay: number | null }

type Payload = {
  inputTokens?: number
  outputTokens?: number
  cacheReadTokens?: number
  cacheCreationTokens?: number
  contextTokens?: number | null
  contextWindow?: number | null
  limits?: Limits | null
  apiKeySource?: string | null
}

export type Usage = {
  context: { tokens: number; window: number } | null
  /** Tokens somados de todos os turnos desta sessão. */
  totalTokens: number
  /** Da conta, não da sessão: vale o aviso mais recente que a UI viu. */
  limits: Limits | null
  auth: string | null
}

const usageEvents = (events: SessionEventDto[]) => events.filter((e) => e.type === 'usage')

export function usageOf(
  sessionId: string | undefined,
  all: Record<string, SessionEventDto[]>,
  progress: Record<string, Progress> = {},
  /** O que o Claude Code respondeu fora de um turno, e quando. */
  account?: { catalog: CatalogDto | undefined; at: number },
): Usage {
  const usage: Usage = { context: null, totalTokens: 0, limits: null, auth: null }
  for (const event of (sessionId && all[sessionId]) || []) {
    // Compactar ou limpar muda o que ocupa a janela antes do próximo turno.
    if (event.type === 'context') {
      const { kind, postTokens } = event.payload as { kind?: string; postTokens?: number | null }
      const left = kind === 'cleared' ? 0 : postTokens
      if (usage.context && left != null) usage.context = { ...usage.context, tokens: left }
    }
    if (event.type !== 'usage') continue
    const p = event.payload as Payload
    usage.totalTokens +=
      (p.inputTokens ?? 0) + (p.outputTokens ?? 0) + (p.cacheReadTokens ?? 0) + (p.cacheCreationTokens ?? 0)
    if (p.contextTokens && p.contextWindow) usage.context = { tokens: p.contextTokens, window: p.contextWindow }
    if (p.apiKeySource) usage.auth = p.apiKeySource === 'none' ? 'Subscription' : 'Anthropic API'
  }
  const live = sessionId ? progress[sessionId] : undefined
  if (live) {
    const tokens = live.contextTokens ?? usage.context?.tokens
    const window = live.contextWindow ?? usage.context?.window
    if (tokens != null && window) usage.context = { tokens, window }
  }
  if (account?.catalog?.subscription) usage.auth ??= 'Subscription'

  // Os limites são da conta: vale o aviso mais recente, venha de onde vier.
  const seen: { limits: Limits; at: number }[] = Object.values(all)
    .flatMap(usageEvents)
    .flatMap((e) => {
      const { limits } = e.payload as Payload
      return limits ? [{ limits, at: e.createdAt }] : []
    })
  for (const p of Object.values(progress)) if (p.limits) seen.push({ limits: p.limits, at: p.at })
  if (account?.catalog?.limits) seen.push({ limits: account.catalog.limits, at: account.at })
  usage.limits = seen.sort((a, b) => a.at - b.at).at(-1)?.limits ?? null
  return usage
}
