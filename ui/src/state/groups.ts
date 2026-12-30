// SPDX-License-Identifier: AGPL-3.0-or-later
// Grupos da sidebar: o que está recolhido e o tipo do arrasto.
import { useState } from 'react'

/** Tipo próprio, para um arquivo ou texto arrastado de fora não valer como workspace. */
export const DRAG_TYPE = 'application/x-aidle-workspace'

const COLLAPSED = 'aidle-collapsed-groups'

export function useCollapsed() {
  const [closed, setClosed] = useState<string[]>(() => {
    try {
      return JSON.parse(localStorage.getItem(COLLAPSED) ?? '[]') as string[]
    } catch {
      return []
    }
  })
  const toggle = (key: string) => {
    const next = closed.includes(key) ? closed.filter((k) => k !== key) : [...closed, key]
    setClosed(next)
    try {
      localStorage.setItem(COLLAPSED, JSON.stringify(next))
    } catch {
      /* sem storage: vale só agora */
    }
  }
  return { isOpen: (key: string) => !closed.includes(key), toggle }
}

const SCOPE = 'aidle-repo-scope'

/** Repositórios escolhidos na sidebar; lista vazia = todos. */
export function useRepoScope() {
  const [selected, setSelected] = useState<string[]>(() => {
    try {
      return JSON.parse(localStorage.getItem(SCOPE) ?? '[]') as string[]
    } catch {
      return []
    }
  })
  const set = (next: string[]) => {
    setSelected(next)
    try {
      localStorage.setItem(SCOPE, JSON.stringify(next))
    } catch {
      /* sem storage: vale só agora */
    }
  }
  return { selected, set }
}

const GROUP_BY = 'aidle-group-by'
export type GroupBy = 'status' | 'folder'

/** Eixo da lista de workspaces: por status ou por pasta. Nunca os dois juntos. */
export function useGroupBy() {
  const [value, setValue] = useState<GroupBy>(() => {
    try {
      return localStorage.getItem(GROUP_BY) === 'folder' ? 'folder' : 'status'
    } catch {
      return 'status'
    }
  })
  const set = (next: GroupBy) => {
    setValue(next)
    try {
      localStorage.setItem(GROUP_BY, next)
    } catch {
      /* sem storage: vale só agora */
    }
  }
  return { value, set }
}
