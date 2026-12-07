export const mac = /Mac/.test(navigator.userAgent)

/** Como o atalho aparece nas dicas dos botões. */
export const shortcut = (key: string, alt = false) =>
  mac ? `${alt ? '⌥' : ''}⌘${key}` : `Ctrl+${alt ? 'Alt+' : ''}${key}`
