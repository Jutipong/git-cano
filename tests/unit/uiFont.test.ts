import { describe, expect, it } from 'vitest'

import { buildUiFontFamily, DEFAULT_UI_FONT_FAMILY } from '../../src/renderer/src/utils/uiFont'

describe('buildUiFontFamily', () => {
    it('keeps the default stack on blank input', () => {
        expect(buildUiFontFamily('')).toBe(DEFAULT_UI_FONT_FAMILY)
        expect(buildUiFontFamily('   ')).toBe(DEFAULT_UI_FONT_FAMILY)
    })

    it('leads a bare name over the default stack', () => {
        expect(buildUiFontFamily('OpenMono Nerd')).toBe(`'OpenMono Nerd', ${DEFAULT_UI_FONT_FAMILY}`)
    })

    it('quotes the picked family and drops stray quotes', () => {
        expect(buildUiFontFamily("'OpenMono Nerd'")).toBe(`'OpenMono Nerd', ${DEFAULT_UI_FONT_FAMILY}`)
    })
})
