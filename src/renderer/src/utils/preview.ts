/**
 * Read-only file preview supports rendered markdown and pretty-printed JSON. Single source of truth for both the file context menu and the
 * DiffView header button.
 */
export function isPreviewablePath(path: string): boolean {
    const lower = path.toLowerCase()
    return lower.endsWith('.md') || lower.endsWith('.markdown') || lower.endsWith('.mdown') || lower.endsWith('.json')
}

/**
 * HTML and PDF are not rendered in the preview modal — they open with the OS default app instead: the browser keeps an HTML page's own CSS,
 * scripts and relative assets, and the PDF association shows the document. Single source of truth for the file context menu and the DiffView
 * header button.
 */
export function isBrowserPreviewPath(path: string): boolean {
    const lower = path.toLowerCase()
    return lower.endsWith('.html') || lower.endsWith('.htm') || lower.endsWith('.pdf')
}
