// Light / dark theme. `system` follows `prefers-color-scheme`; an explicit choice is kept in
// localStorage. The `.dark` class on <html> is what the CSS keys off (see app.css); index.html
// applies it before first paint so there is no flash.

export type ThemePref = 'system' | 'light' | 'dark'

const KEY = 'theme'
const media = window.matchMedia('(prefers-color-scheme: dark)')

function stored(): ThemePref {
  try {
    const v = localStorage.getItem(KEY)
    return v === 'light' || v === 'dark' ? v : 'system'
  } catch {
    return 'system'
  }
}

export const theme = $state({ pref: stored() })

function apply() {
  const dark = theme.pref === 'dark' || (theme.pref === 'system' && media.matches)
  document.documentElement.classList.toggle('dark', dark)
}
media.addEventListener('change', apply)
apply()

export function setTheme(pref: ThemePref) {
  theme.pref = pref
  try {
    if (pref === 'system') localStorage.removeItem(KEY)
    else localStorage.setItem(KEY, pref)
  } catch {
    // storage unavailable (private mode): the choice just won't persist
  }
  apply()
}

const ORDER: ThemePref[] = ['system', 'light', 'dark']
export const cycleTheme = () => setTheme(ORDER[(ORDER.indexOf(theme.pref) + 1) % ORDER.length])
