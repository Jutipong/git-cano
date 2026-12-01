/**
 * Terminal body colour schemes (Settings → Terminal → Background) — pure colour logic, no DOM and no electron imports, so it stays
 * unit-testable (see `tests/unit/terminalSchemes.test.ts`). `TerminalView.vue` reads the live theme tokens and hands them in; the store
 * persists the pick. Only the four colours xterm's theme accepts are produced here — the 16 ANSI colours stay xterm's defaults and
 * `minimumContrastRatio: 4.5` lifts any cell that sinks below AA on the chosen body.
 */

export type TerminalBackgroundScheme = 'theme' | 'soft' | 'paper' | 'custom'

export interface TerminalBackgroundOption {
    value: TerminalBackgroundScheme
    label: string
    /** One line under the segmented control in Settings — says what the picked scheme does. */
    hint: string
}

export const TERMINAL_BACKGROUND_OPTIONS: TerminalBackgroundOption[] = [
    { value: 'theme', label: 'Theme', hint: 'The app canvas — the terminal has always used this.' },
    { value: 'soft', label: 'Soft', hint: 'One surface step lighter than the canvas; everything around it stays put.' },
    { value: 'paper', label: 'Paper', hint: 'A warm paper body with dark ink, whatever theme is active.' },
    { value: 'custom', label: 'Custom', hint: 'Any background colour; the text and cursor adapt to how light it is.' },
]

export const DEFAULT_TERMINAL_BACKGROUND: TerminalBackgroundScheme = 'theme'

/** A soft near-black picked by default for Custom (reads as a terminal, sits lighter than the dark canvas). */
export const DEFAULT_TERMINAL_BACKGROUND_COLOR = '#1c1c26'

/**
 * Ink, cursor and selection that pair with a light body. Fixed palette rather than theme tokens: a paper terminal is deliberately the
 * same in every theme, and the dark themes' bright accents (a #30d158 cursor) vanish on paper.
 */
export const TERMINAL_PAPER_COLORS = {
    background: '#f3f0e8',
    foreground: '#22262e',
    cursor: '#17803d',
    selectionBackground: '#d9d4c7',
} as const

/** The live theme tokens a scheme can draw from — `TerminalView` resolves these from `document.documentElement`. */
export interface TerminalThemeTokens {
    canvas: string
    surface1: string
    text: string
    green: string
    surfaceHover: string
}

export interface TerminalColors {
    background: string
    foreground: string
    cursor: string
    selectionBackground: string
}

/** Selection tint for a light custom body — translucent black blends over the picked colour, like xterm's own defaults. */
const LIGHT_BODY_SELECTION = '#00000026'

/**
 * Relative luminance (WCAG 2.x): 0 for black, 1 for white. Anything that is not a `#rrggbb` string reads as black, which keeps the
 * light-ink branch as the fail-safe for a malformed pick.
 */
export function relativeLuminance(hex: string): number {
    if (!isHexColor(hex)) return 0
    const channels = [1, 3, 5].map(offset => {
        const value = parseInt(hex.slice(offset, offset + 2), 16) / 255
        return value <= 0.03928 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4
    })
    return 0.2126 * channels[0] + 0.7152 * channels[1] + 0.0722 * channels[2]
}

/**
 * True when a body of this colour wants dark ink. `0.25` sits just above the crossover (~0.215) where near-black ink starts to beat the
 * theme's light text — below it both hover around 4:1, above it dark ink pulls ahead quickly.
 */
export function isLightBackground(hex: string): boolean {
    return relativeLuminance(hex) > 0.25
}

export function isTerminalBackgroundScheme(value: unknown): value is TerminalBackgroundScheme {
    return value === 'theme' || value === 'soft' || value === 'paper' || value === 'custom'
}

export function isHexColor(value: unknown): value is string {
    return typeof value === 'string' && /^#[0-9a-f]{6}$/i.test(value)
}

/**
 * The four colours xterm needs for the picked scheme. `theme` reproduces what the terminal used before this setting existed
 * (`--canvas` / `--text` / `--green` / `--surface-hover`), so an untouched profile looks identical.
 */
export function resolveTerminalColors(
    scheme: TerminalBackgroundScheme,
    customColor: string,
    tokens: TerminalThemeTokens
): TerminalColors {
    const themedBody: TerminalColors = {
        background: tokens.canvas,
        foreground: tokens.text,
        cursor: tokens.green,
        selectionBackground: tokens.surfaceHover,
    }
    switch (scheme) {
        case 'soft':
            return { ...themedBody, background: tokens.surface1 }
        case 'paper':
            return { ...TERMINAL_PAPER_COLORS }
        case 'custom': {
            const background = isHexColor(customColor) ? customColor : DEFAULT_TERMINAL_BACKGROUND_COLOR
            if (!isLightBackground(background)) return { ...themedBody, background }
            return {
                background,
                foreground: TERMINAL_PAPER_COLORS.foreground,
                cursor: TERMINAL_PAPER_COLORS.cursor,
                selectionBackground: LIGHT_BODY_SELECTION,
            }
        }
        case 'theme':
        default:
            return themedBody
    }
}
