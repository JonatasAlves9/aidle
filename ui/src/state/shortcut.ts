// SPDX-License-Identifier: AGPL-3.0-or-later
// O atalho global, no formato que o shell entende ("Control+Alt+KeyM").
//
// O padrão é Ctrl+Alt+M (⌃⌥M). Alt+Space abre o menu da janela no Windows e é usado por
// lançadores no macOS; ⌘Space e Ctrl+Space são do sistema; Ctrl/⌘+Shift+Space é de gerenciadores
// de senha; ⌘/Ctrl+Shift+M é de editores e de reuniões. ⌃⌥M não é atalho de nenhum dos dois
// sistemas. Ressalvas: com o VoiceOver ligado, ⌃⌥ é a tecla dele; e em alguns teclados
// (alemão, por exemplo) Ctrl+Alt é o AltGr.
import { mac } from './platform'

const MODIFIER = /^(Control|Alt|Shift|Meta|OS)(Left|Right)?$|^(CapsLock|Fn|FnLock)$/

type Keys = Pick<KeyboardEvent, 'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey' | 'code'>

/** `null` enquanto só há modificadores apertados. */
export function accelerator(e: Keys): string | null {
  if (!e.code || MODIFIER.test(e.code)) return null
  const mods = [e.ctrlKey && 'Control', e.altKey && 'Alt', e.shiftKey && 'Shift', e.metaKey && 'Super']
  return [...mods.filter(Boolean), e.code].join('+')
}

const SYMBOLS: Record<string, string> = mac
  ? { Control: '⌃', Alt: '⌥', Shift: '⇧', Super: '⌘' }
  : { Control: 'Ctrl+', Alt: 'Alt+', Shift: 'Shift+', Super: 'Win+' }

export function describe(value: string): string {
  return value
    .split('+')
    .map((part) => SYMBOLS[part] ?? part.replace(/^(Key|Digit)/, '').replace(/^Arrow/, ''))
    .join('')
}

/** Atalhos que o sistema (ou todo app) já usa: registrá-los "funciona" e atrapalha. */
const RESERVED = mac
  ? [
      'Super+Space', 'Alt+Super+Space', 'Control+Space', 'Control+Alt+Space', 'Control+Super+Space',
      'Super+Tab', 'Super+KeyQ', 'Super+KeyW', 'Super+KeyH', 'Super+KeyM', 'Super+KeyC', 'Super+KeyV',
      'Super+KeyX', 'Super+KeyZ', 'Super+KeyA', 'Super+KeyS', 'Shift+Super+Digit3', 'Shift+Super+Digit4',
      'Shift+Super+Digit5', 'Alt+Super+Escape', 'Control+ArrowUp', 'Control+ArrowDown',
      'Control+ArrowLeft', 'Control+ArrowRight',
    ]
  : [
      'Alt+Space', 'Alt+Tab', 'Alt+F4', 'Control+Escape', 'Control+Alt+Delete', 'Control+KeyC',
      'Control+KeyV', 'Control+KeyX', 'Control+KeyZ', 'Control+KeyA', 'Control+KeyS',
    ]

/** Por que o atalho não serve, ou `null`. */
export function refusal(value: string): string | null {
  const parts = value.split('+')
  const key = parts.at(-1)!
  const strong = parts.some((p) => p === 'Control' || p === 'Alt' || p === 'Super')
  if (!strong && !/^F\d+$/.test(key)) return `Add ${mac ? '⌃, ⌥ or ⌘' : 'Ctrl or Alt'} to the shortcut.`
  if (RESERVED.includes(value) || (!mac && parts.includes('Super')))
    return `${describe(value)} is used by the system. Pick another one.`
  return null
}
