// SPDX-License-Identifier: AGPL-3.0-or-later
// Voltar e avançar entre as telas. Um workspace arquivado some do caminho.
import type { Route } from './store'

export type Trail = { route: Route; past: Route[]; future: Route[] }

const LIMIT = 50

const same = (a: Route, b: Route) => JSON.stringify(a) === JSON.stringify(b)

const alive = (route: Route, workspaces: Set<string>) => route.name !== 'workspace' || workspaces.has(route.id)

/** Ir a uma tela nova apaga o que havia à frente. */
export function visit({ route, past, future }: Trail, to: Route): Trail {
  if (same(route, to)) return { route, past, future }
  return { route: to, past: [...past, route].slice(-LIMIT), future: [] }
}

export const canTravel = (side: Route[], workspaces: Set<string>) => side.some((r) => alive(r, workspaces))

/** `past` termina na tela anterior; `future` começa na seguinte. */
export function travel(trail: Trail, delta: -1 | 1, workspaces: Set<string>): Trail {
  let { route, past, future } = trail
  const usable = (r: Route) => alive(r, workspaces) && !same(r, route)
  if (delta === -1) {
    const at = past.findLastIndex(usable)
    if (at < 0) return trail
    return { route: past[at], past: past.slice(0, at), future: [route, ...future] }
  }
  const at = future.findIndex(usable)
  if (at < 0) return trail
  return { route: future[at], past: [...past, route], future: future.slice(at + 1) }
}
