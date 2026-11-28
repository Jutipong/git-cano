/**
 * Read-only file preview supports rendered markdown and pretty-printed JSON. Single source of truth for both the file context menu and the
 * DiffView header button.
 */
export function isPreviewablePath(path: string): boolean {
    const lower = path.toLowerCase()
    return lower.endsWith('.md') || lower.endsWith('.markdown') || lower.endsWith('.mdown') || lower.endsWith('.json')
}

/**
 * HTML is not rendered in the preview modal — it opens in the OS default browser instead, so the page keeps its own CSS, scripts and relative
 * assets. Single source of truth for the file context menu and the DiffView header button.
 */
export function isBrowserPreviewPath(path: string): boolean {
    const lower = path.toLowerCase()
    return lower.endsWith('.html') || lower.endsWith('.htm')
}
