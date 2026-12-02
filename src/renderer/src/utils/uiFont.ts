/**
 * Interface (system) font stack — Settings → Appearance → Font family. Pure string logic, so it stays unit-testable; the ui store writes the
 * result to `--font-ui` on the document root. The terminal's own family lives in `terminalFont.ts` and never shares this setting.
 */

/** App-chrome stack when no override is picked — mirrors the default `--font-ui` token in `styles.css`. */
export const DEFAULT_UI_FONT_FAMILY = "-apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif"

/**
 * Build the interface stack for a picked family. Blank keeps the theme's default stack; a bare name leads the default stack so glyphs the face
 * lacks (Thai included) fall back to the OS UI font. No explicit Thai chain here — the browser shapes interface text, not a fixed cell grid.
 */
export function buildUiFontFamily(family: string): string {
    const name = family.trim()
    if (!name) return DEFAULT_UI_FONT_FAMILY
    return `'${name.replace(/'/g, '')}', ${DEFAULT_UI_FONT_FAMILY}`
}
