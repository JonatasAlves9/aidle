// SPDX-License-Identifier: AGPL-3.0-or-later
import { createContext, useContext } from 'react'
import type { Actions, State } from './store'

export const Ctx = createContext<{ state: State; actions: Actions } | null>(null)

export function useStore() {
  const v = useContext(Ctx)
  if (!v) throw new Error('useStore fora do StoreProvider')
  return v
}
