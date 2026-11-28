import { expect, test, type Page } from '@playwright/test'

import { loadFixtures } from './fixtures'
import { launchApp, type AppHandle } from './launch'

const fx = loadFixtures()

test.describe.configure({ mode: 'serial' })

let handle: AppHandle
let page: Page

test.beforeAll(async () => {
    handle = await launchApp([fx.mainRepo])
    page = handle.page
    await expect(page.locator('.graph-row').first()).toBeVisible()
})

test.afterAll(async () => {
    await handle?.app.close()
})

test('markdown preview renders sanitized content', async () => {
    await page.locator('.file-row', { hasText: 'notes.md' }).first().click()
    await expect(page.locator('.diff-editor-actions button[data-editor="default"]')).toBeVisible()
    await expect(page.locator('.diff-editor-actions button[data-editor="vscode"]')).toBeVisible()
    await expect(page.locator('.diff-preview-btn')).toBeVisible()
    await page.locator('.diff-preview-btn').click()
    await expect(page.locator('.preview-view')).toBeVisible()
    await expect(page.locator('.md-preview')).toContainText('Rendered')
    await expect(page.locator('.md-preview strong')).toContainText('markdown')
    await page.locator('.preview-view .diff-close-btn').click()
    await expect(page.locator('.preview-view')).toHaveCount(0)
})

test('json preview pretty-prints with token colors', async () => {
    await page.locator('.file-row', { hasText: 'data.json' }).first().click()
    await expect(page.locator('.diff-preview-btn')).toBeVisible()
    await page.locator('.diff-preview-btn').click()
    await expect(page.locator('.json-preview')).toContainText('"version": 2')
    await expect(page.locator('.json-preview .jk').first()).toBeVisible()
    await page.locator('.preview-view .diff-close-btn').click()
})

test('Alt+Enter toggles fullscreen on the overlay on top', async () => {
    await page.locator('.file-row', { hasText: 'notes.md' }).first().click()
    const diff = page.locator('.diff-view')
    await expect(diff).toBeVisible()
    await page.keyboard.press('Alt+Enter')
    await expect(diff).toHaveClass(/fullscreen/)
    await page.keyboard.press('Alt+Enter')
    await expect(diff).not.toHaveClass(/fullscreen/)

    // The preview mounts above the diff and takes the key; the two share one fullscreen mode, so both follow.
    await page.locator('.diff-preview-btn').click()
    const preview = page.locator('.preview-view')
    await expect(preview).toBeVisible()
    await page.keyboard.press('Alt+Enter')
    await expect(preview).toHaveClass(/fullscreen/)
    await expect(diff).toHaveClass(/fullscreen/)
    await page.keyboard.press('Alt+Enter')
    await expect(preview).not.toHaveClass(/fullscreen/)
    await expect(diff).not.toHaveClass(/fullscreen/)
    await page.locator('.preview-view .diff-close-btn').click()
    await expect(preview).toHaveCount(0)
})

test('a preview opened over a fullscreen diff opens fullscreen and stays on top', async () => {
    const diff = page.locator('.diff-view')
    await page.keyboard.press('Alt+Enter')
    await expect(diff).toHaveClass(/fullscreen/)

    await page.locator('.diff-preview-btn').click()
    const preview = page.locator('.preview-view')
    await expect(preview).toBeVisible()
    await expect(preview).toHaveClass(/fullscreen/)
    // A plain click fails when the fullscreen diff covers the preview — that is the regression.
    await page.locator('.preview-view .diff-close-btn').click({ timeout: 5000 })
    await expect(preview).toHaveCount(0)
    await expect(diff).toHaveClass(/fullscreen/)

    await page.keyboard.press('Alt+Enter')
    await expect(diff).not.toHaveClass(/fullscreen/)
})

test('html files open in the OS browser instead of the preview modal', async () => {
    await page.locator('.file-row', { hasText: 'page.html' }).first().click({ button: 'right' })
    await expect(page.locator('.file-context-menu')).toBeVisible()
    await expect(page.locator('.file-context-menu-item', { hasText: 'Open in browser' })).toBeVisible()
    await expect(page.locator('.file-context-menu-item', { hasText: 'Preview' })).toHaveCount(0)
    await page.keyboard.press('Escape')
    await expect(page.locator('.file-context-menu')).toHaveCount(0)

    // No click on the action itself — it would launch the real browser. The DiffView header must offer it too.
    await page.locator('.file-row', { hasText: 'page.html' }).first().click()
    await expect(page.locator('.diff-browser-btn')).toBeVisible()
    await expect(page.locator('.diff-preview-btn')).toHaveCount(0)
    await page.keyboard.press('Escape')
    await expect(page.locator('.diff-view')).toHaveCount(0)
})

test('file history modal opens from the file context menu', async () => {
    await page.locator('.file-row', { hasText: 'notes.md' }).first().click({ button: 'right' })
    await expect(page.locator('.file-context-menu')).toBeVisible()
    await expect(page.locator('.file-context-menu-item[data-editor="default"]')).toBeVisible()
    await expect(page.locator('.file-context-menu-item[data-editor="vscode"]')).toBeVisible()
    await page.locator('.file-context-menu-item', { hasText: 'View history' }).click()
    await expect(page.locator('.history-view')).toBeVisible()
    await expect(page.locator('.history-row').first()).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(page.locator('.history-view')).toHaveCount(0)
})

test('editor actions are offered for worktree and committed files', async () => {
    await page.locator('.file-row', { hasText: 'notes.md' }).first().click({ button: 'right' })
    await expect(page.locator('.file-context-menu-wrap')).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(page.locator('.file-context-menu')).toHaveCount(0)
    // The preview/history tests leave the floating diff open; Escape closes only the top layer at a time.
    await page.keyboard.press('Escape')
    await expect(page.locator('.diff-view')).toHaveCount(0)

    await page.locator('.graph-row').nth(1).click()
    const commitFile = page.locator('.commit-file-block .file-row').first()
    await expect(commitFile).toBeVisible()
    await commitFile.click({ button: 'right' })
    await expect(page.locator('.file-context-menu')).toBeVisible()
    await expect(page.locator('.file-context-menu-item[data-editor="default"]')).toBeVisible()
    await expect(page.locator('.file-context-menu-item[data-editor="vscode"]')).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(page.locator('.file-context-menu')).toHaveCount(0)

    await commitFile.click()
    await expect(page.locator('.diff-editor-actions button[data-editor="default"]')).toBeVisible()
    await expect(page.locator('.diff-editor-actions button[data-editor="vscode"]')).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(page.locator('.diff-view')).toHaveCount(0)
})

test('copy file name is offered for already-committed files in the all-files view', async () => {
    await page.locator('.file-scope-btn').click()
    const committedFile = page.locator('.file-row', { hasText: 'readme.md' }).first()
    await expect(committedFile).toBeVisible()
    await committedFile.click({ button: 'right' })
    await expect(page.locator('.file-context-menu')).toBeVisible()
    await page.locator('.file-context-menu-item', { hasText: 'Copy file name' }).click()
    await expect(page.locator('.toast').filter({ hasText: 'File name copied' })).toBeVisible()
    await page.locator('.file-scope-btn').click()
})

test('reflog modal opens from the command palette', async () => {
    await page.keyboard.press('Control+p')
    await expect(page.locator('.palette')).toBeVisible()
    await page.locator('.palette-input').fill('reflog')
    await page.locator('.palette-item', { hasText: 'Reflog' }).click()
    await expect(page.locator('.reflog-row').first()).toBeVisible()
    await page.locator('.reflog-modal .commit-close-btn').click()
    await expect(page.locator('.reflog-row')).toHaveCount(0)
})
