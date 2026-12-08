// SPDX-License-Identifier: AGPL-3.0-or-later
// O que o campo de mensagem mostra de uso e MCPs, tirado dos eventos `usage` gravados.
import type { SessionEventDto } from '../api/generated/SessionEventDto'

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
  mcpServers?: McpServer[] | null
}

export type McpServer = { name: string; status: string; tools: number }

export type Usage = {
  context: { tokens: number; window: number } | null
  /** Tokens somados de todos os turnos desta sessão. */
  totalTokens: number
  /** Da conta, não da sessão: vale o aviso mais recente que a UI viu. */
  limits: Limits | null
  auth: string | null
}

const usageEvents = (events: SessionEventDto[]) => events.filter((e) => e.type === 'usage')

export function usageOf(sessionId: string | undefined, all: Record<string, SessionEventDto[]>): Usage {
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
  const latest = Object.values(all)
    .flatMap(usageEvents)
    .filter((e) => (e.payload as Payload).limits)
    .sort((a, b) => a.id - b.id)
    .at(-1)
  usage.limits = latest ? ((latest.payload as Payload).limits ?? null) : null
  return usage
}

/**
 * Os servidores MCP do último turno desta sessão ou, antes dele, o mais recente das outras
 * sessões do workspace. `null` enquanto nenhum turno terminou.
 */
export function mcpOf(
  sessionId: string | undefined,
  workspaceSessions: string[],
  all: Record<string, SessionEventDto[]>,
): McpServer[] | null {
  const latest = (ids: string[]) =>
    ids
      .flatMap((id) => usageEvents(all[id] ?? []))
      .filter((e) => (e.payload as Payload).mcpServers)
      .sort((a, b) => a.id - b.id)
      .at(-1)
  const event = latest(sessionId ? [sessionId] : []) ?? latest(workspaceSessions)
  return event ? ((event.payload as Payload).mcpServers ?? null) : null
}
