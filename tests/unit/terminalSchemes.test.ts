import { describe, expect, it } from 'vitest'

import {
    DEFAULT_TERMINAL_BACKGROUND,
    DEFAULT_TERMINAL_BACKGROUND_COLOR,
    isHexColor,
    isLightBackground,
    isTerminalBackgroundScheme,
    relativeLuminance,
    resolveTerminalColors,
    TERMINAL_BACKGROUND_OPTIONS,
    TERMINAL_PAPER_COLORS,
    type TerminalThemeTokens,
} from '../../src/renderer/src/utils/terminalSchemes'

/** The dark theme's tokens — the profile the terminal has always painted on. */
const DARK_TOKENS: TerminalThemeTokens = {
    canvas: '#0f0f14',
    surface1: '#1a1a22',
    text: '#f5f5f7',
    green: '#30d158',
    surfaceHover: '#2b2b3a',
}

/** WCAG contrast ratio between two opaque hex colours. */
function contrast(a: string, b: string): number {
    const first = relativeLuminance(a)
    const second = relativeLuminance(b)
    const [light, dark] = first > second ? [first, second] : [second, first]
    return (light + 0.05) / (dark + 0.05)
}

describe('option catalog', () => {
    it('offers the four schemes with the theme as the default', () => {
        expect(TERMINAL_BACKGROUND_OPTIONS.map(option => option.value)).toEqual(['theme', 'soft', 'paper', 'custom'])
        expect(DEFAULT_TERMINAL_BACKGROUND).toBe('theme')
        expect(isHexColor(DEFAULT_TERMINAL_BACKGROUND_COLOR)).toBe(true)
    })

    it('accepts every scheme and rejects anything else', () => {
        for (const option of TERMINAL_BACKGROUND_OPTIONS) expect(isTerminalBackgroundScheme(option.value)).toBe(true)
        expect(isTerminalBackgroundScheme('dark')).toBe(false)
        expect(isTerminalBackgroundScheme(undefined)).toBe(false)
    })
})

describe('isHexColor', () => {
    it('takes exactly #rrggbb, either case', () => {
        expect(isHexColor('#0f0f14')).toBe(true)
        expect(isHexColor('#ABCDEF')).toBe(true)
        expect(isHexColor('#fff')).toBe(false)
        expect(isHexColor('0f0f14')).toBe(false)
        expect(isHexColor('rebeccapurple')).toBe(false)
        expect(isHexColor(12)).toBe(false)
    })
})

describe('isLightBackground', () => {
    it('reads dark bodies as dark and paper bodies as light', () => {
        expect(isLightBackground('#0f0f14')).toBe(false)
        expect(isLightBackground('#1c1c26')).toBe(false)
        expect(isLightBackground(TERMINAL_PAPER_COLORS.background)).toBe(true)
        expect(isLightBackground('#ffffff')).toBe(true)
    })

    it('keeps a malformed colour on the themed light-ink path', () => {
        expect(relativeLuminance('nope')).toBe(0)
    })
})

describe('resolveTerminalColors', () => {
    it('reproduces the pre-setting terminal for the default scheme', () => {
        expect(resolveTerminalColors('theme', DEFAULT_TERMINAL_BACKGROUND_COLOR, DARK_TOKENS)).toEqual({
            background: DARK_TOKENS.canvas,
            foreground: DARK_TOKENS.text,
            cursor: DARK_TOKENS.green,
            selectionBackground: DARK_TOKENS.surfaceHover,
        })
    })

    it('lifts only the body one surface step for soft', () => {
        const theme = resolveTerminalColors('theme', '', DARK_TOKENS)
        const soft = resolveTerminalColors('soft', '', DARK_TOKENS)
        expect(soft.background).toBe(DARK_TOKENS.surface1)
        expect(soft.foreground).toBe(theme.foreground)
        expect(soft.cursor).toBe(theme.cursor)
        expect(relativeLuminance(soft.background)).toBeGreaterThan(relativeLuminance(theme.background))
    })

    it('paints paper light with dark ink, readable in any theme', () => {
        const paper = resolveTerminalColors('paper', '', DARK_TOKENS)
        expect(paper.background).toBe(TERMINAL_PAPER_COLORS.background)
        expect(paper.foreground).toBe(TERMINAL_PAPER_COLORS.foreground)
        expect(contrast(paper.foreground, paper.background)).toBeGreaterThanOrEqual(4.5)
        expect(contrast(paper.cursor, paper.background)).toBeGreaterThanOrEqual(3)
        // The selection tint has to stay visible against the body it sits on.
        expect(paper.selectionBackground).not.toBe(paper.background)
    })

    it('gives a dark custom colour the theme text and a light one dark ink', () => {
        const dark = resolveTerminalColors('custom', '#101014', DARK_TOKENS)
        expect(dark.background).toBe('#101014')
        expect(dark.foreground).toBe(DARK_TOKENS.text)
        expect(dark.selectionBackground).toBe(DARK_TOKENS.surfaceHover)

        const light = resolveTerminalColors('custom', '#f5f0e6', DARK_TOKENS)
        expect(light.background).toBe('#f5f0e6')
        expect(light.foreground).toBe(TERMINAL_PAPER_COLORS.foreground)
        expect(contrast(light.foreground, light.background)).toBeGreaterThanOrEqual(4.5)
    })

    it('falls back to the default custom colour when the stored value is malformed', () => {
        expect(resolveTerminalColors('custom', 'chartreuse', DARK_TOKENS).background).toBe(DEFAULT_TERMINAL_BACKGROUND_COLOR)
        expect(resolveTerminalColors('custom', '', DARK_TOKENS).background).toBe(DEFAULT_TERMINAL_BACKGROUND_COLOR)
    })
})
