// SPDX-License-Identifier: AGPL-3.0-or-later
import { useId, type ReactNode } from 'react'
import { ChevronDown } from 'lucide-react'

/** Uma linha de configuração: texto à esquerda, controle à direita (ou embaixo, se `stacked`). */
export function Row({
  title,
  desc,
  hint,
  stacked,
  children,
}: {
  title: string
  desc?: ReactNode
  hint?: ReactNode
  stacked?: boolean
  children?: ReactNode
}) {
  return (
    <div className="srow" data-stacked={stacked}>
      <div className="srow-text">
        <h3>{title}</h3>
        {desc && <p>{desc}</p>}
        {hint && <p className="hint">{hint}</p>}
      </div>
      {children && <div className="srow-control">{children}</div>}
    </div>
  )
}

export function Toggle({ checked, onChange, label, disabled }: { checked: boolean; onChange: (v: boolean) => void; label: string; disabled?: boolean }) {
  return (
    <button
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      className="switch"
      onClick={() => onChange(!checked)}
    >
      <span />
    </button>
  )
}

export function Select<T extends string>({
  value,
  options,
  onChange,
  label,
}: {
  value: T
  options: { value: T; label: string }[] | readonly T[]
  onChange: (v: T) => void
  label: string
}) {
  const list = options.map((o) => (typeof o === 'string' ? { value: o as T, label: o } : (o as { value: T; label: string })))
  return (
    <label className="sselect">
      <span className="sr-only">{label}</span>
      <select value={value} onChange={(e) => onChange(e.target.value as T)}>
        {list.map((o) => (
          <option key={o.value} value={o.value}>
            {o.label}
          </option>
        ))}
      </select>
      <ChevronDown size={14} className="icon" aria-hidden="true" />
    </label>
  )
}

export function Segmented<T extends string>({
  value,
  options,
  onChange,
  label,
}: {
  value: T
  options: { value: T; label: string }[]
  onChange: (v: T) => void
  label: string
}) {
  return (
    <div className="modes" role="group" aria-label={label}>
      {options.map((o) => (
        <button key={o.value} className="mode" aria-pressed={value === o.value} onClick={() => onChange(o.value)}>
          {o.label}
        </button>
      ))}
    </div>
  )
}

export function TextField({
  value,
  onChange,
  label,
  mono,
  width,
  placeholder,
}: {
  value: string
  onChange: (v: string) => void
  label: string
  mono?: boolean
  width?: number
  placeholder?: string
}) {
  const id = useId()
  return (
    <label htmlFor={id} className="sfield" style={width ? { width } : undefined}>
      <span className="sr-only">{label}</span>
      <input
        id={id}
        value={value}
        placeholder={placeholder}
        spellCheck={false}
        className={mono ? 'mono' : undefined}
        onChange={(e) => onChange(e.target.value)}
      />
    </label>
  )
}

export function TextArea({ value, onChange, label, rows = 3 }: { value: string; onChange: (v: string) => void; label: string; rows?: number }) {
  return (
    <label className="sfield sfield--area">
      <span className="sr-only">{label}</span>
      <textarea value={value} rows={rows} spellCheck={false} className="mono" onChange={(e) => onChange(e.target.value)} />
    </label>
  )
}
