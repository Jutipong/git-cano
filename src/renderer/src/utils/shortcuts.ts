/** Single source of truth for keyboard shortcuts — used by the global keydown handler and the ShortcutsModal. */

export const isMac = /mac/i.test(navigator.platform)
/** Windows-only features (e.g. the git status accelerators) gate their UI on this. */
export const isWindows = /win/i.test(navigator.platform)

export type ShortcutGroupId = 'sync' | 'repo' | 'terminal' | 'views' | 'general'

export interface ShortcutGroup {
    id: ShortcutGroupId
    title: string
}

export const SHORTCUT_GROUPS: ShortcutGroup[] = [
    { id: 'sync', title: 'Sync' },
    { id: 'repo', title: 'Repository' },
    { id: 'terminal', title: 'Terminal' },
    { id: 'views', title: 'Views' },
    { id: 'general', title: 'General' },
]

export interface ShortcutDef {
    id: string
    label: string
    group: ShortcutGroupId
    mac: string[]
    win: string[]
}

export const SHORTCUTS: ShortcutDef[] = [
    { id: 'fetch', label: 'Fetch', group: 'sync', mac: ['Ctrl+Shift+↓', 'Ctrl+Shift+F'], win: ['Ctrl+Shift+↓', 'Ctrl+Shift+F'] },
    { id: 'pull', label: 'Pull', group: 'sync', mac: ['Ctrl+↓', 'Ctrl+Shift+L'], win: ['Ctrl+↓', 'Ctrl+Shift+L'] },
    { id: 'push', label: 'Push', group: 'sync', mac: ['Ctrl+↑', 'Ctrl+Shift+P'], win: ['Ctrl+↑', 'Ctrl+Shift+P'] },
    { id: 'openRepo', label: 'Open repo', group: 'repo', mac: ['Ctrl+O'], win: ['Ctrl+O'] },
    { id: 'cloneRepo', label: 'Clone repo', group: 'repo', mac: ['Ctrl+N'], win: ['Ctrl+N'] },
    { id: 'closeTab', label: 'Close tab / terminal', group: 'repo', mac: ['Ctrl+W'], win: ['Ctrl+W'] },
    { id: 'terminal', label: 'Toggle / focus terminal', group: 'terminal', mac: ['Ctrl+`'], win: ['Ctrl+`'] },
    // Labels inside the Terminal card drop the word "terminal" — the card title already says it.
    { id: 'terminalNewTab', label: 'New tab', group: 'terminal', mac: ['Ctrl+T'], win: ['Ctrl+T'] },
    { id: 'terminalTabNext', label: 'Next tab', group: 'terminal', mac: ['Ctrl+Tab', 'Alt+→'], win: ['Ctrl+Tab', 'Alt+→'] },
    {
        id: 'terminalTabPrev',
        label: 'Previous tab',
        group: 'terminal',
        mac: ['Ctrl+Shift+Tab', 'Alt+←'],
        win: ['Ctrl+Shift+Tab', 'Alt+←'],
    },
    {
        id: 'terminalPaneFocus',
        label: 'Move focus between panes',
        group: 'terminal',
        mac: ['Alt+Shift+←', 'Alt+Shift+→', 'Alt+Shift+↑', 'Alt+Shift+↓'],
        win: ['Alt+Shift+←', 'Alt+Shift+→', 'Alt+Shift+↑', 'Alt+Shift+↓'],
    },
    { id: 'terminalRenameTab', label: 'Rename tab', group: 'terminal', mac: ['Alt+R'], win: ['Alt+R'] },
    {
        id: 'terminalRenamePane',
        label: 'Rename terminal in split',
        group: 'terminal',
        mac: ['Shift+Alt+R'],
        win: ['Shift+Alt+R'],
    },
    { id: 'terminalFullHeight', label: 'Full height', group: 'terminal', mac: ['Alt+Enter'], win: ['Alt+Enter'] },
    { id: 'terminalClosePanel', label: 'Close panel', group: 'terminal', mac: [], win: ['Alt+F4'] },
    { id: 'overlayFullscreen', label: 'Fullscreen diff / preview / conflict', group: 'views', mac: ['Alt+Enter'], win: ['Alt+Enter'] },
    { id: 'sidebarMini', label: 'Toggle mini sidebar', group: 'views', mac: ['Ctrl+B'], win: ['Ctrl+B'] },
    { id: 'searchCommits', label: 'Search commits', group: 'general', mac: ['⌘F'], win: ['Ctrl+F'] },
    { id: 'settings', label: 'Open settings', group: 'general', mac: ['Ctrl+,'], win: ['Ctrl+,'] },
    { id: 'commandPalette', label: 'Command palette', group: 'general', mac: ['Ctrl+P', 'Shift+Shift'], win: ['Ctrl+P', 'Shift+Shift'] },
    { id: 'shortcuts', label: 'Show shortcuts', group: 'general', mac: ['?'], win: ['?'] },
]

export type SyncShortcutId = 'push' | 'pull' | 'fetch'

/** Fixed defaults — the Default button in settings always restores these. */
export const SYNC_SHORTCUT_DEFAULTS: Record<SyncShortcutId, string> = {
    push: 'Ctrl+ArrowUp',
    pull: 'Ctrl+ArrowDown',
    fetch: 'Ctrl+Shift+ArrowDown',
}

/**
 * Fixed secondary sync combos, always active alongside the customizable defaults above (not editable in Settings and not cleared by Reset).
 * Unlike the arrow defaults they run in the capture-phase handler, so they also fire while the terminal panel has focus.
 */
export const SYNC_SHORTCUT_ALIASES: Record<SyncShortcutId, string> = {
    fetch: 'Ctrl+Shift+F',
    pull: 'Ctrl+Shift+L',
    push: 'Ctrl+Shift+P',
}

/** Shortcuts customizable in Settings → Shortcuts. '?' and zoom stay fixed. */
export type CustomShortcutId = SyncShortcutId | 'openRepo' | 'cloneRepo' | 'searchCommits' | 'settings' | 'commandPalette' | 'terminal'

export const CUSTOM_SHORTCUT_IDS: CustomShortcutId[] = [
    'fetch',
    'pull',
    'push',
    'openRepo',
    'cloneRepo',
    'searchCommits',
    'settings',
    'commandPalette',
    'terminal',
]

/**
 * Platform a custom shortcut override applies to. Combos stay canonical ("Ctrl+…", Cmd counts as Ctrl) — only the stored value differs per
 * platform.
 */
export type ShortcutPlatform = 'mac' | 'win'

export const SHORTCUT_PLATFORMS: ShortcutPlatform[] = ['mac', 'win']

/** Per-platform overrides for one shortcut id. Absent platform = use SHORTCUT_DEFAULTS. */
export type ShortcutOverrideEntry = Partial<Record<ShortcutPlatform, string>>

/** Persisted custom shortcuts. Empty = use SHORTCUT_DEFAULTS everywhere. */
export type ShortcutOverrideMap = Partial<Record<CustomShortcutId, ShortcutOverrideEntry>>

/** Platform of the current runtime. */
export function currentPlatform(): ShortcutPlatform {
    return isMac ? 'mac' : 'win'
}

/** Effective defaults for every customizable shortcut. */
export const SHORTCUT_DEFAULTS: Record<CustomShortcutId, string> = {
    ...SYNC_SHORTCUT_DEFAULTS,
    openRepo: 'Ctrl+O',
    cloneRepo: 'Ctrl+N',
    searchCommits: 'Ctrl+F',
    settings: 'Ctrl+,',
    commandPalette: 'Ctrl+P',
    terminal: 'Ctrl+`',
}

/**
 * Fixed combos a custom shortcut must not override (app zoom, close tab, terminal tabs/full height — captured before xterm / above the busy
 * gate).
 */
const RESERVED_COMBOS = new Set([
    'Ctrl+=',
    'Ctrl+-',
    'Ctrl+0',
    'Ctrl+W',
    // Mini sidebar (fixed; the shell keeps Ctrl+B while the terminal panel has focus).
    'Ctrl+B',
    // Terminal tabs: Ctrl+T opens a shell, Ctrl+Tab / Ctrl+Shift+Tab and Alt+←/→ cycle while the panel has focus.
    'Ctrl+T',
    'Ctrl+Tab',
    'Ctrl+Shift+Tab',
    'Alt+ArrowLeft',
    'Alt+ArrowRight',
    // Split panes: Alt+Shift+arrows move between the panes while the panel has focus and a split is on screen.
    'Shift+Alt+ArrowLeft',
    'Shift+Alt+ArrowRight',
    'Shift+Alt+ArrowUp',
    'Shift+Alt+ArrowDown',
    // Kept reserved with the rest of the fixed set even though the pre-swap Alt+↑/↓ no longer has a handler.
    'Alt+ArrowUp',
    'Alt+ArrowDown',
    // Rename one terminal inside a group while the panel has focus.
    'Shift+Alt+R',
    // Terminal full height while the panel has focus (captured before xterm); elsewhere the diff / preview / conflict fullscreen.
    'Alt+Enter',
    // Fixed secondary sync aliases (captured before xterm, so they also fire from a focused shell).
    'Ctrl+Shift+F',
    'Ctrl+Shift+L',
    'Ctrl+Shift+P',
])

/** Punctuation keys whose `event.code` name differs from the character in a canonical combo. */
const CODE_KEYS: Record<string, string> = {
    Backquote: '`',
    Minus: '-',
    Equal: '=',
    BracketLeft: '[',
    BracketRight: ']',
    Backslash: '\\',
    Semicolon: ';',
    Quote: "'",
    Comma: ',',
    Period: '.',
    Slash: '/',
    IntlBackslash: '\\',
}

/** Physical-key fallback: `KeyO` → "O", `Digit0` → "0", `Comma` → ",", … */
function keyFromCode(code: string): string | null {
    if (/^Key[A-Z]$/.test(code)) return code.slice(3)
    if (/^Digit\d$/.test(code)) return code.slice(5)
    return CODE_KEYS[code] ?? null
}

/**
 * Every main key a KeyboardEvent could stand for, most specific first.
 *
 * `event.key` follows the active layout: Thai/Cyrillic/Arabic report a local character, and some layouts keep an ASCII label on a key that
 * sits elsewhere on a US board (a Thai backquote key can report "_"). Neither source wins alone — printable ASCII comes first because that
 * is the character printed on the key (AZERTY `a` on the physical Q key), then the physical QWERTY position (`event.code`) so Ctrl+P still
 * fires from the P key of a Thai keyboard and Ctrl+` from the key beside "1". Callers match any candidate; named keys ignore the layout and
 * yield exactly one.
 */
export function mainKeysOf(event: Pick<KeyboardEvent, 'key' | 'code'>): string[] {
    const key = event.key
    if (key === 'Control' || key === 'Shift' || key === 'Alt' || key === 'Meta' || key === 'Unidentified') return []
    // Named keys (ArrowUp, Tab, Enter, F4, Escape, Space…) already ignore the layout.
    if (key.length > 1) return [key]
    if (key === ' ') return ['Space']
    const keys: string[] = []
    if (key.charCodeAt(0) < 0x80) keys.push(key.toUpperCase())
    const fromCode = keyFromCode(event.code)
    if (fromCode && !keys.includes(fromCode)) keys.push(fromCode)
    return keys
}

/** Every canonical combo a KeyboardEvent could be ("Ctrl+`" and "Ctrl+_" for one backquote key). Cmd counts as Ctrl. */
export function eventToCombos(event: KeyboardEvent): string[] {
    const parts: string[] = []
    if (event.ctrlKey || event.metaKey) parts.push('Ctrl')
    if (event.shiftKey) parts.push('Shift')
    if (event.altKey) parts.push('Alt')
    if (parts.length === 0) return []
    const comboPrefix = `${parts.join('+')}+`
    return mainKeysOf(event).map(key => `${comboPrefix}${key}`)
}

/** Normalize a KeyboardEvent to its preferred canonical combo ("Ctrl+Shift+ArrowDown"). Cmd counts as Ctrl. */
export function eventToCombo(event: KeyboardEvent): string | null {
    return eventToCombos(event)[0] ?? null
}

/** "Ctrl+ArrowUp" → "Ctrl+↑" for display. */
export function formatCombo(combo: string): string {
    return combo.replaceAll('ArrowUp', '↑').replaceAll('ArrowDown', '↓').replaceAll('ArrowLeft', '←').replaceAll('ArrowRight', '→')
}

/** Canonical combo → macOS display ("Ctrl+Shift+ArrowDown" → "⌘+Shift+↓"). */
export function formatComboMac(combo: string): string {
    return formatCombo(combo).replaceAll('Ctrl', '⌘')
}

/** A valid custom sync combo requires Ctrl (or Cmd) plus a main key. */
export function isValidSyncCombo(combo: string): boolean {
    const parts = combo.split('+')
    if (parts.length < 2 || parts[0] !== 'Ctrl') return false
    const main = parts[parts.length - 1]!
    return main !== 'Ctrl' && main !== 'Shift' && main !== 'Alt' && main !== 'Meta' && main.length > 0
}

/** True when the combo is taken by a fixed shortcut or another customizable id (pass effective values). */
export function isReservedCombo(combo: string, effective: Partial<Record<string, string>>, except?: string): boolean {
    if (RESERVED_COMBOS.has(combo)) return true
    for (const [id, value] of Object.entries(effective)) {
        if (id !== except && value === combo) return true
    }
    return false
}
