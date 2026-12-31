// SPDX-License-Identifier: AGPL-3.0-or-later
// Um personagem num canvas. Os dados dele só viram pixels: nunca SVG nem HTML.
import { useEffect, useRef, useSyncExternalStore } from 'react'
import type { CharacterDocument } from '../api/generated/CharacterDocument'
import type { CharacterStateName } from '../state/characterState'
import { useStore } from '../state/ctx'

const QUERY = '(prefers-reduced-motion: reduce)'

function subscribe(onChange: () => void) {
  const media = window.matchMedia(QUERY)
  media.addEventListener('change', onChange)
  return () => media.removeEventListener('change', onChange)
}

/** A preferência do app ou a do sistema. */
function useReducedMotion(): boolean {
  const { state } = useStore()
  const system = useSyncExternalStore(subscribe, () => window.matchMedia(QUERY).matches)
  return state.settings.reduceMotion || system
}

export function CharacterSprite({
  character,
  state = 'idle',
  scale = 4,
  paused = false,
  label,
}: {
  character: CharacterDocument
  state?: CharacterStateName
  /** Pixels de tela por pixel do desenho; arredondado para um inteiro. */
  scale?: number
  paused?: boolean
  label?: string
}) {
  const canvas = useRef<HTMLCanvasElement>(null)
  const frame = useRef(0)
  const still = useReducedMotion()
  // O que o personagem não desenha cai no `idle`.
  const animation = character.states[state] ?? character.states.idle
  const [width, height] = character.size
  const zoom = Math.max(1, Math.round(scale))

  useEffect(() => {
    frame.current = 0
  }, [animation])

  useEffect(() => {
    const ctx = canvas.current?.getContext('2d')
    if (!ctx) return
    const draw = () => {
      ctx.clearRect(0, 0, width, height)
      const rows = animation.frames[still ? 0 : frame.current] ?? animation.frames[0]
      rows.forEach((row, y) => {
        for (let x = 0; x < row.length; x++) {
          const color = character.palette[row[x]]
          if (row[x] === '.' || !color) continue
          ctx.fillStyle = color
          ctx.fillRect(x, y, 1, 1)
        }
      })
    }
    draw()
    if (still || paused || animation.frames.length < 2) return
    const loop = animation.loop !== false
    const timer = window.setInterval(() => {
      const next = frame.current + 1
      if (next >= animation.frames.length && !loop) return window.clearInterval(timer)
      frame.current = next % animation.frames.length
      draw()
    }, 1000 / animation.fps)
    return () => window.clearInterval(timer)
  }, [character, animation, width, height, still, paused])

  return (
    <canvas
      ref={canvas}
      className="sprite"
      width={width}
      height={height}
      style={{ width: width * zoom, height: height * zoom }}
      role="img"
      aria-label={label ?? `${character.name}, ${state}`}
    />
  )
}
