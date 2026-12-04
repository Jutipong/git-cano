import { expect, test, type Page } from '@playwright/test'

import { loadFixtures } from './fixtures'
import { launchApp, type AppHandle } from './launch'

const fx = loadFixtures()

test.describe.configure({ mode: 'serial' })

let handle: AppHandle
let page: Page

test.beforeAll(async () => {
    handle = await launchApp([fx.treeRepo])
    page = handle.page
    await expect(page.locator('.graph-row').first()).toBeVisible()
})

test.afterAll(async () => {
    await handle?.app.close()
})

function folder(path: string) {
    return page.locator('.dir-row').filter({ has: page.locator(`.dir-name[title="${path}"]`) })
}

async function expectEveryFolderFolded() {
    const rows = await page.locator('.dir-row').all()
    expect(rows.length).toBeGreaterThan(0)
    await Promise.all(rows.map(row => expect(row).toHaveAttribute('aria-expanded', 'false')))
}

test('all files opens folded on every entry while the changed tree keeps its own folds', async () => {
    // The changed tree starts expanded and is never folded by the all-files view.
    await expect(folder('a')).toHaveAttribute('aria-expanded', 'true')

    await page.getByRole('button', { name: 'View all files' }).click()
    await expect(folder('b')).toBeVisible()
    await expectEveryFolderFolded()

    await folder('b').click()
    await expect(folder('b')).toHaveAttribute('aria-expanded', 'true')
    await expect(folder('b/c')).toBeVisible()

    await page.getByRole('button', { name: 'Show changed files' }).click()
    await expect(folder('a')).toHaveAttribute('aria-expanded', 'true')

    // Coming back folds again, including the folder opened on the previous visit.
    await page.getByRole('button', { name: 'View all files' }).click()
    await expect(folder('b')).toBeVisible()
    await expect(folder('b/c')).toHaveCount(0)
    await expectEveryFolderFolded()
})
