// SPDX-License-Identifier: AGPL-3.0-or-later
import type { RoutineDto } from '../api/generated/RoutineDto'
import type { RoutineRunDto } from '../api/generated/RoutineRunDto'

/** Na ordem do daemon: 0 = segunda. */
export const DAYS = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun']

/** "Weekdays at 08:00" */
export function schedule({ days, time }: Pick<RoutineDto, 'days' | 'time'>): string {
  const which =
    days.length === 7
      ? 'Every day'
      : days.join() === '0,1,2,3,4'
        ? 'Weekdays'
        : days.map((d) => DAYS[d]).join(', ')
  return `${which} at ${time}`
}

/** "Mon, Dec 7, 08:00" */
export const when = (ms: number): string =>
  new Date(ms).toLocaleString('en-US', {
    weekday: 'short',
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
    hourCycle: 'h23',
  })

export const runStatus: Record<RoutineRunDto['status'], { label: string; tone?: 'positive' | 'warning' | 'negative' }> = {
  running: { label: 'Working' },
  waiting: { label: 'Waiting for you', tone: 'warning' },
  done: { label: 'Done', tone: 'positive' },
  nothing: { label: 'Nothing to do' },
  failed: { label: 'Failed', tone: 'negative' },
}
