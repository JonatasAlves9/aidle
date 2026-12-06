export const plural = (n: number, one: string, many = `${one}s`): string => `${n} ${n === 1 ? one : many}`

/** "20 min", "1 h 05 min" */
export function duration(min: number): string {
  if (min < 60) return `${min} min`
  const h = Math.floor(min / 60)
  const m = min % 60
  return m ? `${h} h ${String(m).padStart(2, '0')} min` : `${h} h`
}

export const NEW_SESSION = 'New session'

export const MODELS = ['Sonnet 5.5', 'Opus 5.5', 'Haiku 5.5']
