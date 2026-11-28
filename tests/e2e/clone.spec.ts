import * as fs from 'node:fs'
import * as os from 'node:os'
import * as path from 'node:path'

import { expect, test, type Page } from '@playwright/test'

import { loadFixtures } from './fixtures'
import { launchApp, type AppHandle } from './launch'

const fx = loadFixtures()

test.describe.configure({ mode: 'serial' })

let handle: AppHandle
let page: Page
/** Throwaway clone root seeded as the last-used one, so the modal prefills its Root folder (no native picker in tests). */
let destRoot: string

test.beforeAll(async () => {
    destRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'git-cano-e2e-clone-dest'))
    handle = await launchApp([fx.mainRepo])
    page = handle.page
    await expect(page.locator('.file-row').first()).toBeVisible()
    // `app:getLastCloneRoot` reads <userData>/settings.json on every call, so seeding it after launch is enough.
    const settingsFile = path.join(handle.userData, 'settings.json')
    const settings = fs.existsSync(settingsFile) ? JSON.parse(fs.readFileSync(settingsFile, 'utf8')) : {}
    fs.writeFileSync(settingsFile, JSON.stringify({ ...settings, lastCloneRoot: destRoot }))
})

test.afterAll(async () => {
    // Close the app first — the cloned repo lives under destRoot and the app holds handles to it.
    await handle?.app.close()
    fs.rmSync(destRoot, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 })
})

const modal = () => page.locator('.clone-confirm')
const urlInput = () => modal().locator('#clone-url')
const nameInput = () => modal().locator('#clone-folder')
const destField = () => modal().locator('.clone-dest-field')
const cloneBtn = () => modal().getByRole('button', { name: 'Clone', exact: true })
const folderHint = () => modal().locator('#clone-folder-hint')

const openModal = async () => {
    await page.keyboard.press('Control+n')
    await expect(modal()).toBeVisible()
}

const closeModal = async () => {
    await page.keyboard.press('Escape')
    await expect(modal()).toHaveCount(0)
}

test('clone modal opens focused with the root folder prefilled', async () => {
    await openModal()
    await expect(urlInput()).toBeFocused()
    await expect(destField()).toContainText(path.basename(destRoot))
    await closeModal()
})

test('folder name auto-fills from the URL with the full path hint', async () => {
    await openModal()
    await urlInput().fill(fx.remote.bare)
    await expect(nameInput()).toHaveValue('remote')
    await expect(folderHint()).toContainText(path.join(destRoot, 'remote'))
    await closeModal()
})

test('an edited folder name survives URL changes and is used for the clone', async () => {
    await openModal()
    await urlInput().fill(fx.remote.bare)
    await expect(nameInput()).toHaveValue('remote')
    await nameInput().fill('custom-clone')
    // A different URL must not override the manual edit.
    await urlInput().fill(fx.remote.main)
    await expect(nameInput()).toHaveValue('custom-clone')
    await expect(folderHint()).toContainText(path.join(destRoot, 'custom-clone'))

    await cloneBtn().click()
    await expect(page.locator('.toast').filter({ hasText: 'Repository cloned' })).toBeVisible()
    await expect(modal()).toHaveCount(0)
    await expect(page.locator('.repo-tab', { hasText: 'custom-clone' })).toHaveCount(1)
    expect(fs.existsSync(path.join(destRoot, 'custom-clone', 'readme.md'))).toBe(true)
})

test('invalid and empty folder names disable the Clone button', async () => {
    await openModal()
    await urlInput().fill(fx.remote.bare)
    await expect(nameInput()).toHaveValue('remote')
    await expect(cloneBtn()).toBeEnabled()

    // Windows-forbidden characters.
    await nameInput().fill('bad:name')
    await expect(folderHint()).toContainText('invalid character')
    await expect(cloneBtn()).toBeDisabled()

    // Cleared name — required.
    await nameInput().fill('')
    await expect(folderHint()).toContainText('required')
    await expect(cloneBtn()).toBeDisabled()
    await closeModal()
})
