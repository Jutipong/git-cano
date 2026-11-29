import { describe, expect, it } from 'vitest'

import { DEFAULT_LANE_PALETTE, LANE_PALETTES, isLightTheme, lanePaletteColors } from '../../src/renderer/src/utils/lanePalettes'
import { contrast, oklab, themeTokens } from './helpers/color'

const DARK_THEMES = ['dark', 'dark-modern', 'win9x-dark']
const LIGHT_THEMES = ['light', 'light-retro', 'win9x-opencode']
const canvasOf = (theme: string) => themeTokens(`:root[data-theme='${theme}']`)['--canvas']

function labDistance(a: string, b: string): number {
    const p = oklab(a)
    const q = oklab(b)
    return Math.hypot(p[0] - q[0], p[1] - q[1], p[2] - q[2])
}

describe('lane palettes', () => {
    it('keeps the default palette first so unknown ids fall back to it', () => {
        expect(LANE_PALETTES[0].id).toBe(DEFAULT_LANE_PALETTE)
        expect(lanePaletteColors('no-such-palette', false)).toBe(LANE_PALETTES[0].dark)
        expect(lanePaletteColors('no-such-palette', true)).toBe(LANE_PALETTES[0].light)
    })

    it('splits themes into light paper and dark', () => {
        for (const theme of LIGHT_THEMES) expect(isLightTheme(theme)).toBe(true)
        for (const theme of DARK_THEMES) expect(isLightTheme(theme)).toBe(false)
    })

    describe.each(LANE_PALETTES.map(palette => [palette.id, palette] as const))('%s', (_id, palette) => {
        it('has ten hex colours per tone', () => {
            for (const colors of [palette.dark, palette.light]) {
                expect(colors).toHaveLength(10)
                for (const color of colors) expect(color).toMatch(/^#[0-9A-F]{6}$/)
            }
        })

        it('stays ≥ 4.5:1 on every dark canvas and ≥ 3:1 on every light canvas', () => {
            for (const theme of DARK_THEMES)
                for (const color of palette.dark)
                    expect(contrast(color, canvasOf(theme)), `${color} on ${theme}`).toBeGreaterThanOrEqual(4.5)
            for (const theme of LIGHT_THEMES)
                for (const color of palette.light)
                    expect(contrast(color, canvasOf(theme)), `${color} on ${theme}`).toBeGreaterThanOrEqual(3)
        })

        // Focus mutes every lane but the first on purpose, so its neighbours may sit closer.
        it.skipIf(palette.id === 'focus')('keeps neighbouring lanes (wrap included) ≥ 0.15 apart in OKLab', () => {
            for (const colors of [palette.dark, palette.light])
                colors.forEach((color, i) => {
                    const next = colors[(i + 1) % colors.length]
                    expect(labDistance(color, next), `${color} → ${next}`).toBeGreaterThanOrEqual(0.15)
                })
        })
    })
})
