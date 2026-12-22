// SPDX-License-Identifier: AGPL-3.0-or-later
// Contas sobre o histórico que o daemon devolve.
import type { SessionMetricsDto } from '../api/generated/SessionMetricsDto'
import type { WorkspaceHistoryDto } from '../api/generated/WorkspaceHistoryDto'

export const merged = (e: WorkspaceHistoryDto): boolean => e.pullRequests.some((p) => p.state === 'merged')

/** Finalizada é a que teve algum PR mergeado ou foi marcada como concluída; o resto foi só arquivado. */
export const finished = (e: WorkspaceHistoryDto): boolean => e.completed || merged(e)

export function totals(sessions: SessionMetricsDto[]) {
  const t = { input: 0, output: 0, cacheRead: 0, cacheCreation: 0, cost: 0, tokens: 0 }
  for (const s of sessions) {
    t.input += s.inputTokens
    t.output += s.outputTokens
    t.cacheRead += s.cacheReadTokens
    t.cacheCreation += s.cacheCreationTokens
    t.cost += s.costUsd
  }
  t.tokens = t.input + t.output + t.cacheRead + t.cacheCreation
  return t
}
