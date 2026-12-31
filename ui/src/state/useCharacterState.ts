// SPDX-License-Identifier: AGPL-3.0-or-later
import { useEffect, useState } from 'react'
import { characterState, type CharacterStateName } from './characterState'
import { useStore } from './ctx'

/** Vale para a janela toda: abrir a tela de novo não zera o relógio do sono. */
const openedAt = Date.now()

/** O estado do mascote agora, reavaliado também quando só o tempo passa. */
export function useCharacterState(): CharacterStateName {
  const { state } = useStore()
  const [now, setNow] = useState(openedAt)
  useEffect(() => {
    const tick = () => setNow(Date.now())
    tick()
    const timer = window.setInterval(tick, 500)
    return () => window.clearInterval(timer)
  }, [])
  // Um evento pode ter chegado depois do último tique.
  return characterState(state, Math.max(now, openedAt), openedAt)
}
