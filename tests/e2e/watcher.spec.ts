import { execFileSync } from 'node:child_process'
import * as fs from 'node:fs'
import * as path from 'node:path'

import { expect, test, type Page } from '@playwright/test'

import { loadFixtures } from './fixtures'
import { launchApp, type AppHandle } from './launch'

/**
 * The worktree watcher (Settings → General → Performance) is what makes edits made outside git — agents, editors — show up in Changes
 * without a manual refresh. This spec owns `watchRepo`; the stash scenarios reuse the same repo.
 */
test.describe.configure({ mode: 'serial' })

let handle: AppHandle
let page: Page
let repo: string

function git(args: string[]): void {
    execFileSync('git', args, { cwd: repo, stdio: ['ignore', 'pipe', 'pipe'] })
}

test.beforeAll(async () => {
    repo = loadFixtures().watchRepo
    // A retried run starts from the previous attempt's leftovers.
    git(['checkout', '-f', 'main'])
    git(['reset', '--hard', 'main'])
    git(['clean', '-fd'])
    git(['stash', 'clear'])
    handle = await launchApp([repo])
    page = handle.page
    await page.bringToFront()
    await expect(page.locator('.repo-tab')).toHaveCount(1)
})

test.afterAll(async () => {
    await handle?.app.close()
})

test('file edits made outside git appear in Changes without a manual refresh', async () => {
    const row = page.locator('.file-row', { hasText: 'live.txt' })
    await expect(row).toHaveCount(0)
    fs.writeFileSync(path.join(repo, 'live.txt'), 'written by the test, not git\n')
    await expect(row).toBeVisible({ timeout: 10_000 })
})

test('turning the watcher off stops live updates and turning it back on resumes them', async () => {
    expect(await page.evaluate(() => (window as unknown as { api: any }).api.setWorktreeWatcher(false))).toBe(false)
    fs.writeFileSync(path.join(repo, 'off.txt'), 'written while the watcher is off\n')
    await page.waitForTimeout(2500)
    await expect(page.locator('.file-row', { hasText: 'off.txt' })).toHaveCount(0)

    expect(await page.evaluate(() => (window as unknown as { api: any }).api.setWorktreeWatcher(true))).toBe(true)
    fs.writeFileSync(path.join(repo, 'on-again.txt'), 'written after the watcher is back\n')
    await expect(page.locator('.file-row', { hasText: 'on-again.txt' })).toBeVisible({ timeout: 10_000 })
    // The resumed status refresh also picks up the file written while the watcher was off.
    await expect(page.locator('.file-row', { hasText: 'off.txt' })).toBeVisible()
})

test('stash and reapply keeps local changes across a branch switch', async () => {
    fs.writeFileSync(path.join(repo, 'shared.txt'), 'same on both branches\nlocal edit\n')
    fs.writeFileSync(path.join(repo, 'untracked-switch.txt'), 'untracked\n')

    const result = await page.evaluate(() =>
        (window as unknown as { api: any }).api.checkout('other', 'stash')
    )
    expect(result).toEqual({ stashKept: false })

    const status = await page.evaluate(() => (window as unknown as { api: any }).api.status())
    expect(status.branch).toBe('other')
    expect(fs.readFileSync(path.join(repo, 'shared.txt'), 'utf8')).toContain('local edit')
    expect(fs.existsSync(path.join(repo, 'untracked-switch.txt'))).toBe(true)
    expect(await page.evaluate(() => (window as unknown as { api: any }).api.stashes())).toHaveLength(0)
})

test('a stash that cannot be reapplied is reported and kept', async () => {
    fs.writeFileSync(path.join(repo, 'shared.txt'), 'same on both branches\nanother local edit\n')

    const result = await page.evaluate(() =>
        (window as unknown as { api: any }).api.checkout('clash', 'stash')
    )
    expect(result).toEqual({ stashKept: true })

    const status = await page.evaluate(() => (window as unknown as { api: any }).api.status())
    expect(status.branch).toBe('clash')
    expect(status.files.some((file: { path: string }) => file.path === 'shared.txt')).toBe(true)
    expect(await page.evaluate(() => (window as unknown as { api: any }).api.stashes())).toHaveLength(1)
})
