/**
 * User-installed fonts the webview cannot see by itself. WKWebView (the Tauri shell on macOS) only exposes the fonts that ship with the OS,
 * so a font installed into `~/Library/Fonts` reads as missing even though Electron's Chromium renders it. The Tauri adapter
 * (`api/tauri.ts`) registers a source backed by `src-tauri/src/fonts.rs`: its families count as installed, and `loadNativeFont` feeds a
 * family's files to `FontFace` so the page can paint it. Electron never registers a source, so all of this stays inert there.
 */
import { ref } from 'vue'

export interface NativeFontFace {
    id: number
    /** CSS `font-weight` descriptor — one weight, or `min max` for a variable font. */
    weight: string
    style: string
}

export interface NativeFontSource {
    families(): Promise<string[]>
    faces(family: string): Promise<NativeFontFace[]>
    file(id: number): Promise<ArrayBuffer>
}

let source: NativeFontSource | null = null
const known = new Set<string>()
const loads = new Map<string, Promise<boolean>>()

/**
 * Bumped when the family list arrives and after each family loads. Reading it inside `isNativeFont` makes computeds that check a font
 * re-run, and font consumers (TerminalView, GraphView) watch it to re-measure once a face is really paintable.
 */
export const nativeFontsVersion = ref(0)

export function setNativeFontSource(next: NativeFontSource): void {
    source = next
    void next
        .families()
        .then(list => {
            for (const name of list) known.add(name.toLowerCase())
            nativeFontsVersion.value += 1
        })
        .catch(() => {})
}

/** True when the family is a user-installed font the source can load (reactive through `nativeFontsVersion`). */
export function isNativeFont(family: string): boolean {
    void nativeFontsVersion.value
    return known.has(family.trim().toLowerCase())
}

/**
 * Load a family's faces into `document.fonts` once. Resolves false without a source, for a family the source does not know, or when loading
 * fails — callers fall back as if the font were missing.
 */
export function loadNativeFont(family: string): Promise<boolean> {
    const name = family.trim()
    const key = name.toLowerCase()
    if (!source || !name) return Promise.resolve(false)
    const pending = loads.get(key)
    if (pending) return pending
    const from = source
    const load = (async () => {
        const faces = await from.faces(name)
        if (!faces.length) return false
        await Promise.all(
            faces.map(async face => {
                const font = new FontFace(name, await from.file(face.id), { weight: face.weight, style: face.style })
                document.fonts.add(await font.load())
            })
        )
        nativeFontsVersion.value += 1
        return true
    })().catch(() => false)
    loads.set(key, load)
    return load
}
