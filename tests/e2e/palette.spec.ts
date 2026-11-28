import { expect, test, type Page } from '@playwright/test'

import { loadFixtures } from './fixtures'
import { launchApp, type AppHandle } from './launch'

const fx = loadFixtures()

test.describe.configure({ mode: 'serial' })

let handle: AppHandle
let page: Page

test.beforeAll(async () => {
    handle = await launchApp([fx.mainRepo, fx.opsRepo], { workspaces: { Alt: [fx.extraRepos[0]] } })
    page = handle.page
    await expect(page.locator('.repo-tab')).toHaveCount(2)
})

test.afterAll(async () => {
    await handle?.app.close()
})

test('Stash changes opens the create-stash dialog', async () => {
    // main-repo is the dirty fixture, so the command is offered (it hides on a clean tree, like the toolbar button).
    await page.keyboard.press('Control+p')
    await page.locator('.palette-input').fill('stash')
    await page.locator('.palette-item', { hasText: 'Stash changes' }).click()

    await expect(page.locator('.palette')).toBeHidden()
    const dialog = page.getByRole('dialog', { name: 'Create stash' })
    await expect(dialog).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(dialog).toBeHidden()
})

test('outer search finds repos without entering Repo… mode', async () => {
    await page.keyboard.press('Control+p')
    await expect(page.locator('.palette')).toBeVisible()
    await page.locator('.palette-input').fill('ops')

    // No drill-in needed: the Repositories section appears at the outermost level.
    await expect(page.locator('.palette-section-header', { hasText: 'Repositories' })).toBeVisible()
    const hit = page.locator('.palette-item', { hasText: 'ops-repo' })
    await expect(hit).toBeVisible()

    await page.keyboard.press('Enter')
    await expect(page.locator('.palette')).toBeHidden()
    await expect(page.locator('.repo-tab.active')).toContainText('ops-repo')
})

test('Open in… drills into a target list and escapes back', async () => {
    await page.keyboard.press('Control+p')
    await page.locator('.palette-item', { hasText: 'Open in…' }).click()

    await expect(page.locator('.palette-chip', { hasText: 'Open in' })).toBeVisible()
    await expect(page.locator('.palette-item', { hasText: 'Open in: Folder' })).toBeVisible()
    await expect(page.locator('.palette-item', { hasText: 'Open in: Terminal' })).toBeVisible()
    await expect(page.locator('.palette-item', { hasText: 'Open in: VS Code' })).toBeVisible()

    // Esc backs out to commands instead of closing — nothing was launched.
    await page.keyboard.press('Escape')
    await expect(page.locator('.palette-chip')).toBeHidden()
    await expect(page.locator('.palette-item', { hasText: 'Pull' })).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(page.locator('.palette')).toBeHidden()
})

test('outer search finds branches and checks out the picked one', async () => {
    // ops-repo is the clean fixture — make sure it is active, create the branch there, then
    // reswitch tabs so the branch list loads fresh (the store cannot know about the api-side creation).
    await page.locator('.repo-tab', { hasText: 'ops-repo' }).click()
    await expect(page.locator('.repo-tab.active')).toContainText('ops-repo')
    await page.evaluate(() => (window as unknown as { api: any }).api.createBranch('feature-palette', false))
    await page.locator('.repo-tab', { hasText: 'main-repo' }).click()
    await expect(page.locator('.repo-tab.active')).toContainText('main-repo')
    await page.locator('.repo-tab', { hasText: 'ops-repo' }).click()
    await expect(page.locator('.repo-tab.active')).toContainText('ops-repo')
    await expect(page.locator('.graph-row').first()).toBeVisible()

    await page.keyboard.press('Control+p')
    await page.locator('.palette-input').fill('feature-palette')

    await expect(page.locator('.palette-section-header', { hasText: 'Branches' })).toBeVisible()
    await page.locator('.palette-item', { hasText: 'feature-palette' }).click()

    await expect(page.locator('.palette')).toBeHidden()
    await expect(page.locator('.toast', { hasText: 'Checked out feature-palette' })).toBeVisible()
    const current = await page.evaluate(() =>
        (window as unknown as { api: any }).api.branches().then((b: any) => b.local.find((x: any) => x.current)?.name)
    )
    expect(current).toBe('feature-palette')
})

test('palette marks the active repo, branch and workspace', async () => {
    // Repo: the tab that is open carries the Active pill.
    await page.keyboard.press('Control+p')
    await page.locator('.palette-item', { hasText: 'Repo…' }).click()
    const activeRepo = page.locator('.palette-item.current', { hasText: 'ops-repo' })
    await expect(activeRepo.locator('.palette-badge')).toHaveText('Active')

    // Branch: the checked-out branch is listed (it used to be filtered out), leads the list, and picking
    // it only closes the palette instead of checking it out again.
    await page.keyboard.press('Escape')
    await page.locator('.palette-item', { hasText: 'Branch…' }).click()
    const activeBranch = page.locator('.palette-item.current')
    await expect(activeBranch).toHaveCount(1)
    await expect(activeBranch).toContainText('feature-palette')
    await expect(activeBranch.locator('.palette-badge')).toHaveText('Active')
    await expect(page.locator('.palette-item').first()).toHaveClass(/current/)
    await activeBranch.click()
    await expect(page.locator('.palette')).toBeHidden()
    const current = await page.evaluate(() =>
        (window as unknown as { api: any }).api.branches().then((b: any) => b.local.find((x: any) => x.current)?.name)
    )
    expect(current).toBe('feature-palette')

    // Workspace: the one in use shows the same pill, not a muted hint.
    await page.keyboard.press('Control+p')
    await page.locator('.palette-item', { hasText: 'Workspace…' }).click()
    const activeWorkspace = page.locator('.palette-item.current')
    await expect(activeWorkspace).toHaveCount(1)
    await expect(activeWorkspace).toContainText('Main')
    await expect(activeWorkspace.locator('.palette-badge')).toHaveText('Active')
    await page.keyboard.press('Escape')
    await page.keyboard.press('Escape')
    await expect(page.locator('.palette')).toBeHidden()
})

test('outer search finds workspaces and switches to the picked one', async () => {
    await page.keyboard.press('Control+p')
    await page.locator('.palette-input').fill('alt')

    await expect(page.locator('.palette-section-header', { hasText: 'Workspaces' })).toBeVisible()
    await page.locator('.palette-item', { hasText: 'Alt' }).first().click()

    await expect(page.locator('.palette')).toBeHidden()
    await expect(page.locator('.workspace-btn-name')).toHaveText('Alt')
    await expect(page.locator('.repo-tab')).toHaveCount(1)
    await expect(page.locator('.repo-tab.active')).toContainText('extra-1')
})

test('outer search finds Settings tabs and opens the picked one', async () => {
    await page.keyboard.press('Control+p')

    // "setting(s)" answers with the tab rows too, not just the base Settings command.
    await page.locator('.palette-input').fill('setting')
    await expect(page.locator('.palette-item .palette-label', { hasText: /^Appearance$/ })).toBeVisible()
    await expect(page.locator('.palette-item .palette-label', { hasText: /^General$/ })).toBeVisible()

    // Typed tab names surface as their own section, like repos/branches.
    await page.locator('.palette-input').fill('shortcut')
    await expect(page.locator('.palette-section-header', { hasText: 'Settings' })).toBeVisible()
    await page.locator('.palette-item', { hasText: 'Shortcuts' }).click()

    await expect(page.locator('.palette')).toBeHidden()
    await expect(page.locator('.tools-modal')).toBeVisible()
    await expect(page.locator('.tools-tabs .graph-filter.active')).toContainText('Shortcuts')

    await page.locator('.tools-modal .commit-close-btn').click()
    await expect(page.locator('.tools-modal')).toHaveCount(0)

    // Closing clears the palette's deep-link: a plain reopen lands on the first tab (General) again.
    await page.keyboard.press('Control+,')
    await expect(page.locator('.tools-tabs .graph-filter.active')).toContainText('General')
    await page.locator('.tools-modal .commit-close-btn').click()
})
