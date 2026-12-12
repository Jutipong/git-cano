import { expect, test, type Page } from '@playwright/test'

import { RIGHT_PANEL_MIN_WIDTH, SIDEBAR_MIN_WIDTH } from '../../src/renderer/src/utils/panelLayout'
import { loadFixtures } from './fixtures'
import { launchApp, type AppHandle } from './launch'

const fx = loadFixtures()

test.describe.configure({ mode: 'serial' })

let handle: AppHandle
let page: Page

test.beforeAll(async () => {
    handle = await launchApp([fx.mainRepo, fx.opsRepo])
    page = handle.page
    await expect(page.locator('.graph-row').first()).toBeVisible()
    await page.locator('.splash-screen').waitFor({ state: 'detached' })
})

test.afterAll(async () => {
    await handle?.app.close()
})

function activeClass(): Promise<string> {
    return page.evaluate(() => (document.activeElement?.className ?? '').toString())
}

test('commit graph moves selection with the keyboard', async () => {
    const graph = page.locator('.graph-scroll')
    await graph.focus()
    await page.keyboard.press('ArrowDown')
    const first = await graph.getAttribute('aria-activedescendant')
    expect(first).toMatch(/^graph-row-/)
    await expect(page.locator('.graph-row[aria-selected="true"]')).toHaveCount(1)

    await page.keyboard.press('ArrowDown')
    const second = await graph.getAttribute('aria-activedescendant')
    expect(second).not.toBe(first)

    await page.keyboard.press('End')
    await expect(page.locator('.graph-row[aria-selected="true"]')).toBeVisible()
    const last = await graph.getAttribute('aria-activedescendant')
    expect(last).toMatch(/^graph-row-/)

    await page.keyboard.press('Home')
    expect(await graph.getAttribute('aria-activedescendant')).toBe(first)
})

test('commit menu opens from the graph and walks items/submenu with arrows', async () => {
    const graph = page.locator('.graph-scroll')
    await graph.focus()
    await page.keyboard.press('ArrowDown')
    await page.keyboard.press('Shift+F10')

    const menu = page.locator('.commit-menu')
    await expect(menu).toHaveAttribute('role', 'menu')
    await expect(menu).toBeVisible()
    expect(await page.evaluate(() => !!document.activeElement?.closest('.commit-menu'))).toBe(true)

    await page.keyboard.press('ArrowDown')
    expect(await activeClass()).toContain('commit-menu-item')

    const submenuTrigger = page.locator('.commit-menu-item.has-sub')
    await submenuTrigger.focus()
    await page.keyboard.press('ArrowRight')
    await expect(page.locator('.commit-menu-sub')).toBeVisible()
    expect(await page.evaluate(() => !!document.activeElement?.closest('.commit-menu-sub'))).toBe(true)

    await page.keyboard.press('ArrowLeft')
    await expect(submenuTrigger).toBeFocused()
    await page.keyboard.press('Escape')
    await expect(menu).toHaveCount(0)
    await expect(graph).toBeFocused()
})

test('file context submenu supports ArrowRight and Escape', async () => {
    await page.locator('.repo-tab.active').click()
    await expect(page.locator('.file-row', { hasText: 'notes.md' }).first()).toBeVisible()
    await page.locator('.file-row', { hasText: 'notes.md' }).first().click({ button: 'right' })
    const menu = page.locator('.file-context-menu')
    await expect(menu).toHaveAttribute('role', 'menu')
    expect(await page.evaluate(() => !!document.activeElement?.closest('.file-context-menu'))).toBe(true)

    const trigger = page.locator('.file-context-menu-item.has-sub')
    await trigger.focus()
    await page.keyboard.press('ArrowRight')
    await expect(page.locator('.file-context-menu-sub')).toBeVisible()
    expect(await page.evaluate(() => !!document.activeElement?.closest('.file-context-menu-sub'))).toBe(true)

    await page.keyboard.press('Escape')
    await expect(trigger).toBeFocused()
    await page.keyboard.press('Escape')
    await expect(menu).toHaveCount(0)
})

test('branch context menu focuses its first item and walks with arrows', async () => {
    await page.locator('.branch-row').first().click({ button: 'right' })
    const menu = page.locator('.local-branch-menu')
    await expect(menu).toHaveAttribute('role', 'menu')
    expect(await page.evaluate(() => !!document.activeElement?.closest('.local-branch-menu'))).toBe(true)

    await page.keyboard.press('ArrowDown')
    expect(await activeClass()).toContain('local-branch-menu-item')
    await page.keyboard.press('Escape')
    await expect(menu).toHaveCount(0)
})

test('sidebar branch rows are keyboard reachable', async () => {
    const list = page.locator('.section-body[aria-label="Local branches"]')
    await list.focus()
    await page.keyboard.press('ArrowDown')
    expect(await page.evaluate(() => document.activeElement?.classList.contains('branch-row') ?? false)).toBe(true)

    await page.keyboard.press('Shift+F10')
    await expect(page.locator('.local-branch-menu')).toHaveAttribute('role', 'menu')
    await page.keyboard.press('Escape')
    await expect(page.locator('.local-branch-menu')).toHaveCount(0)
})

test('file list rows are keyboard reachable', async () => {
    const list = page.locator('.file-groups')
    await list.focus()
    await page.keyboard.press('ArrowDown')
    expect(await page.evaluate(() => !!document.activeElement?.closest('.dir-row, .file-row'))).toBe(true)

    await page.keyboard.press('Shift+F10')
    await expect(page.locator('.context-menu, .file-context-menu').first()).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(page.locator('.context-menu, .file-context-menu')).toHaveCount(0)
})

test('file history rows are keyboard reachable', async () => {
    await page.locator('.file-row', { hasText: 'notes.md' }).first().click({ button: 'right' })
    await page.locator('.file-context-menu-item', { hasText: 'View history' }).click()
    await expect(page.locator('.history-row').first()).toBeVisible()
    const list = page.locator('.history-list')
    await list.focus()
    await page.keyboard.press('ArrowDown')
    expect(await page.evaluate(() => document.activeElement?.classList.contains('history-row') ?? false)).toBe(true)
    await page.keyboard.press('Enter')
    await expect(page.locator('.history-row.selected').first()).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(page.locator('.history-view')).toHaveCount(0)
})

test('reflog rows are keyboard reachable', async () => {
    await page.keyboard.press('Control+p')
    await page.locator('.palette-input').fill('reflog')
    await page.locator('.palette-item', { hasText: 'Reflog' }).click()
    const list = page.locator('.reflog-list')
    await list.focus()
    await page.keyboard.press('ArrowDown')
    expect(await page.evaluate(() => document.activeElement?.classList.contains('reflog-row') ?? false)).toBe(true)
    await page.keyboard.press('Escape')
    await expect(page.locator('.reflog-row')).toHaveCount(0)
})

test('open repository menu is keyboard navigable', async () => {
    const trigger = page.locator('.tab-new').first()
    await trigger.focus()
    await page.keyboard.press('Enter')
    const menu = page.locator('.context-menu')
    await expect(menu).toBeVisible()
    expect(await activeClass()).toContain('context-menu-item')
    expect(await page.evaluate(() => document.activeElement?.textContent?.includes('Open from local') ?? false)).toBe(true)

    await page.keyboard.press('ArrowDown')
    expect(await page.evaluate(() => document.activeElement?.textContent?.includes('Clone from URL') ?? false)).toBe(true)
    await page.keyboard.press('Escape')
    await expect(menu).toHaveCount(0)
    await expect(trigger).toBeFocused()
})

test('repo tabs move with the arrow keys', async () => {
    const tabs = page.locator('.repo-tab')
    await expect(tabs).toHaveCount(2)
    // Two tabs fit the strip, so the overflow list button stays out of the way.
    await expect(page.getByRole('button', { name: 'All open repositories' })).toHaveCount(0)
    const first = await page.locator('.repo-tab.active .repo-tab-name').textContent()
    await page.locator('.repo-tab.active').focus()

    await page.keyboard.press('ArrowRight')
    await expect(page.locator('.repo-tab.active')).toBeFocused()
    const second = await page.locator('.repo-tab.active .repo-tab-name').textContent()
    expect(second).not.toBe(first)

    await page.keyboard.press('ArrowLeft')
    await expect(page.locator('.repo-tab.active .repo-tab-name')).toHaveText(first ?? '')
})

test('sidebar and changes splitters resize with arrows', async () => {
    const sidebar = page.locator('.panel-splitter[aria-label="Resize sidebar"]')
    expect(await sidebar.getAttribute('aria-valuenow')).toBe('300')
    await sidebar.focus()
    await page.keyboard.press('ArrowRight')
    await expect(sidebar).toHaveAttribute('aria-valuenow', '310')
    await page.keyboard.press('End')
    await expect(sidebar).toHaveAttribute('aria-valuenow', '400')
    await page.keyboard.press('Home')
    await expect(sidebar).toHaveAttribute('aria-valuenow', String(SIDEBAR_MIN_WIDTH))

    const changes = page.locator('.panel-splitter[aria-label="Resize changes panel"]')
    expect(await changes.getAttribute('aria-valuenow')).toBe('360')
    await changes.focus()
    await page.keyboard.press('ArrowLeft')
    await expect(changes).toHaveAttribute('aria-valuenow', '370')
    await page.keyboard.press('Home')
    await expect(changes).toHaveAttribute('aria-valuenow', String(RIGHT_PANEL_MIN_WIDTH))
})

test('terminal splitter resizes with arrows', async () => {
    await page.keyboard.press('Control+`')
    await expect(page.locator('.terminal-view:visible .xterm-helper-textarea')).toBeFocused({ timeout: 30_000 })
    const splitter = page.locator('.terminal-splitter')
    await expect(splitter).toBeVisible()
    const before = Number(await splitter.getAttribute('aria-valuenow'))
    await splitter.focus()
    await page.keyboard.press('ArrowUp')
    await expect(splitter).toHaveAttribute('aria-valuenow', String(before + 10))
    await splitter.focus()
    await page.keyboard.press('ArrowDown')
    await expect(splitter).toHaveAttribute('aria-valuenow', String(before))
    await page.keyboard.press('Control+`')
    await expect(splitter).toHaveCount(0)
})

test('settings tabs move with arrows, Home and End', async () => {
    await page.keyboard.press('Control+,')
    const tabs = page.locator('.settings-nav-item')
    await expect(tabs.first()).toBeVisible()
    await page.locator('.settings-nav-item.active').focus()

    await page.keyboard.press('ArrowRight')
    await expect(page.locator('.settings-nav-item.active')).toContainText('Appearance')
    await expect(page.locator('#settings-panel')).toBeVisible()
    await expect(page.locator('#settings-panel')).toHaveAttribute('aria-labelledby', 'settings-tab-appearance')

    await page.keyboard.press('End')
    await expect(page.locator('.settings-nav-item.active')).toContainText('Shortcuts')
    await page.keyboard.press('Home')
    await expect(page.locator('.settings-nav-item.active')).toContainText('General')

    await page.keyboard.press('Escape')
    await expect(page.locator('.tools-modal')).toHaveCount(0)
})

test('closing a repo tab asks for confirmation', async () => {
    const tabs = page.locator('.repo-tab')
    await expect(tabs).toHaveCount(2)
    const first = tabs.first()
    const name = await first.locator('.repo-tab-name').innerText()

    // Cancel leaves the repo open.
    await first.locator('.tab-close').click()
    await expect(page.locator('#confirm-dialog-title')).toContainText(`Close ${name}`)
    await expect(page.locator('.confirm-dialog')).toContainText('Nothing on disk changes')
    await page.locator('.confirm-dialog button', { hasText: 'Cancel' }).click()
    await expect(tabs).toHaveCount(2)

    // Ctrl+W takes the same confirm before removing the active repo tab.
    await first.locator('.repo-tab-name').click()
    await page.keyboard.press('Control+w')
    await expect(page.locator('#confirm-dialog-title')).toContainText(`Close ${name}`)
    await page.locator('.confirm-dialog button', { hasText: 'Close repo' }).click()
    await expect(tabs).toHaveCount(1)
})
