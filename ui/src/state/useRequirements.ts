// SPDX-License-Identifier: AGPL-3.0-or-later
// O que falta na máquina para o Aidle funcionar. Quem decide é o daemon (`GET /requirements`).
import { useCallback, useEffect, useState } from 'react'
import { api } from '../api/client'
import type { RequirementsDto } from '../api/generated/RequirementsDto'
import { useStore } from './ctx'
import { message } from './format'

export function useRequirements() {
  const { state } = useStore()
  const { connection } = state
  const [requirements, setRequirements] = useState<RequirementsDto | null>(null)
  const [checking, setChecking] = useState(false)
  const [error, setError] = useState<string | null>(null)

  const load = useCallback(
    () =>
      api.requirements().then(
        (found) => {
          setRequirements(found)
          setError(null)
        },
        // Sem resposta (daemon fora ou antigo), nada muda: a tela só aparece com certeza.
        (e) => setError(message(e)),
      ),
    [],
  )
  const check = useCallback(() => {
    setChecking(true)
    void load().finally(() => setChecking(false))
  }, [load])

  useEffect(() => {
    if (connection === 'online') void load()
  }, [connection, load])

  // Quem foi ao terminal instalar e voltou já encontra o status novo.
  const missing = requirements?.ready === false
  useEffect(() => {
    if (!missing) return
    const onFocus = () => void load()
    window.addEventListener('focus', onFocus)
    return () => window.removeEventListener('focus', onFocus)
  }, [missing, load])

  return { requirements, checking, error, check }
}
