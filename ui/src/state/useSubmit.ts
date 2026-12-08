// SPDX-License-Identifier: AGPL-3.0-or-later
import { useState } from 'react'
import { ApiError } from '../api/client'
import { message } from './format'

/** Roda uma ação do formulário: trava o botão e guarda o erro para mostrar ali mesmo. */
export function useSubmit() {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<{ text: string; status: number } | null>(null)
  const run = (action: () => Promise<void>) => {
    setBusy(true)
    setError(null)
    action().then(
      () => setBusy(false),
      (e) => {
        setBusy(false)
        setError({ text: message(e), status: e instanceof ApiError ? e.status : 0 })
      },
    )
  }
  return { busy, error, run }
}
