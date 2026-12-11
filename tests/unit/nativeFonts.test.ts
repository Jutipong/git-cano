import { afterEach, describe, expect, it, vi } from 'vitest'

/** Fresh module per test: the source and the loaded families are module state. */
function load() {
    vi.resetModules()
    return import('../../src/renderer/src/utils/nativeFonts')
}

/** A source method that resolves to `value`. */
const returns =
    <T>(value: T) =>
    () =>
        Promise.resolve(value)

const flush = () => new Promise(resolve => setTimeout(resolve, 0))

afterEach(() => {
    vi.unstubAllGlobals()
})

describe('nativeFonts', () => {
    it('stays inert without a source (Electron)', async () => {
        const fonts = await load()
        expect(fonts.isNativeFont('Maple Mono NFM')).toBe(false)
        await expect(fonts.loadNativeFont('Maple Mono NFM')).resolves.toBe(false)
    })

    it('knows the source families case-insensitively once they arrive', async () => {
        const fonts = await load()
        fonts.setNativeFontSource({ families: returns(['Maple Mono NFM']), faces: returns([]), file: returns(new ArrayBuffer(0)) })
        await flush()
        expect(fonts.isNativeFont(' maple mono nfm ')).toBe(true)
        expect(fonts.isNativeFont('Bogus')).toBe(false)
    })

    it('adds every face to document.fonts once and bumps the version', async () => {
        const added: unknown[] = []
        vi.stubGlobal('document', { fonts: { add: (face: unknown) => added.push(face) } })
        vi.stubGlobal(
            'FontFace',
            class {
                constructor(
                    public family: string,
                    public data: ArrayBuffer,
                    public descriptors: FontFaceDescriptors
                ) {}
                load() {
                    return Promise.resolve(this)
                }
            }
        )
        const fonts = await load()
        const faces = vi.fn(
            returns([
                { id: 0, weight: '400', style: 'normal' },
                { id: 1, weight: '700', style: 'italic' },
            ])
        )
        const file = vi.fn(returns(new ArrayBuffer(4)))
        fonts.setNativeFontSource({ families: returns([]), faces, file })
        const before = fonts.nativeFontsVersion.value
        await expect(fonts.loadNativeFont('OpenMono Nerd')).resolves.toBe(true)
        await expect(fonts.loadNativeFont('openmono nerd')).resolves.toBe(true)
        expect(faces).toHaveBeenCalledTimes(1)
        expect(file).toHaveBeenCalledTimes(2)
        expect(added).toHaveLength(2)
        expect(added[1]).toMatchObject({ family: 'OpenMono Nerd', descriptors: { weight: '700', style: 'italic' } })
        expect(fonts.nativeFontsVersion.value).toBeGreaterThan(before)
    })

    it('reports a family the source cannot load as missing', async () => {
        const fonts = await load()
        fonts.setNativeFontSource({
            families: returns([]),
            faces: returns([{ id: 0, weight: '400', style: 'normal' }]),
            file: () => Promise.reject(new Error('gone')),
        })
        await expect(fonts.loadNativeFont('Gone Mono')).resolves.toBe(false)
        fonts.setNativeFontSource({ families: returns([]), faces: returns([]), file: returns(new ArrayBuffer(0)) })
        await expect(fonts.loadNativeFont('Nothing Mono')).resolves.toBe(false)
    })
})
