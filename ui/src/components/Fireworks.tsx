// SPDX-License-Identifier: AGPL-3.0-or-later
// Três estouros curtos sobre o topo da tela de sucesso. Uma vez só, e nada com movimento reduzido.
import { useEffect, useRef } from 'react'

const BURSTS = [
  // Dos lados do título, nunca em cima dele.
  { x: 0.24, y: 0.5, delay: 0 },
  { x: 0.76, y: 0.36, delay: 220 },
  { x: 0.14, y: 0.3, delay: 440 },
]
const SPARKS = 34
const LIFE = 950
const COLORS = ['--positive', '--accent', '--merged', '--warning']

export function Fireworks() {
  const ref = useRef<HTMLCanvasElement>(null)

  useEffect(() => {
    const canvas = ref.current
    const ctx = canvas?.getContext('2d')
    if (!canvas || !ctx) return
    if (
      document.documentElement.dataset.motion === 'reduced' ||
      window.matchMedia('(prefers-reduced-motion: reduce)').matches
    )
      return

    const { width, height } = canvas.getBoundingClientRect()
    const scale = window.devicePixelRatio || 1
    canvas.width = width * scale
    canvas.height = height * scale
    ctx.scale(scale, scale)

    const style = getComputedStyle(document.documentElement)
    const colors = COLORS.map((c) => style.getPropertyValue(c).trim())
    const bursts = BURSTS.map((b) => ({
      ...b,
      sparks: Array.from({ length: SPARKS }, (_, i) => ({
        angle: (i / SPARKS) * Math.PI * 2 + Math.random() * 0.2,
        reach: 34 + Math.random() * 46,
        color: colors[Math.floor(Math.random() * colors.length)],
      })),
    }))
    const end = Math.max(...BURSTS.map((b) => b.delay)) + LIFE

    let frame = 0
    let start: number | null = null
    const draw = (now: number) => {
      start ??= now
      const elapsed = now - start
      ctx.clearRect(0, 0, width, height)
      for (const burst of bursts) {
        const t = (elapsed - burst.delay) / LIFE
        if (t <= 0 || t >= 1) continue
        // Sai rápido, freia e cai um pouco enquanto apaga.
        const spread = 1 - (1 - t) ** 3
        const tail = 1 - (1 - Math.max(0, t - 0.12)) ** 3
        const fall = 26 * t * t
        ctx.globalAlpha = 1 - t * t
        ctx.lineWidth = 1.5
        ctx.lineCap = 'round'
        for (const s of burst.sparks) {
          const at = (d: number): [number, number] => [
            burst.x * width + Math.cos(s.angle) * s.reach * d,
            burst.y * height + Math.sin(s.angle) * s.reach * d + fall,
          ]
          ctx.strokeStyle = s.color
          ctx.beginPath()
          ctx.moveTo(...at(tail))
          ctx.lineTo(...at(spread))
          ctx.stroke()
        }
      }
      if (elapsed < end) frame = requestAnimationFrame(draw)
      else ctx.clearRect(0, 0, width, height)
    }
    frame = requestAnimationFrame(draw)
    return () => cancelAnimationFrame(frame)
  }, [])

  return <canvas ref={ref} className="fireworks" aria-hidden="true" />
}
