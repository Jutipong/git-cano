import { execFileSync } from 'node:child_process'
import * as fs from 'node:fs'
import * as path from 'node:path'

import { expect, test, type Page } from '@playwright/test'

import { loadFixtures } from './fixtures'
import { launchApp, type AppHandle } from './launch'

/**
 * The worktree watcher (Settings → General → Performance) is what makes edits made outside git — agents, editors — show up in Changes
 * without a manual refresh. The stash/branch-create scenarios reuse the same `watchRepo` (this spec owns it).
 */
test.describe.configure({ mode: 'serial' })

let handle: AppHandle
let page: Page
let repo: string

function git(args: string[]): void {
    execFileSync('git', args, { cwd: repo, stdio: ['ignore', 'pipe', 'pipe'] })
}

function revParse(ref: string): string {
    return execFileSync('git', ['rev-parse', ref], { cwd: repo, encoding: 'utf8' }).trim()
}

/** Puts the shared fixture back on a clean `main` — a retried run or a previous conflict test may have left it dirty. */
function resetToMain(): void {
    git(['stash', 'clear'])
    git(['checkout', '-f', 'main'])
    git(['reset', '--hard', 'main'])
    git(['clean', '-fd'])
}

test.beforeAll(async () => {
    repo = loadFixtures().watchRepo
    resetToMain()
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

test('creating a branch at the current tip skips the stash and keeps staged changes', async () => {
    resetToMain()
    fs.writeFileSync(path.join(repo, 'shared.txt'), 'same on both branches\nstaged edit\n')
    git(['add', 'shared.txt'])

    const result = await page.evaluate(
        (hash: string) => (window as unknown as { api: any }).api.createBranch('from-tip', true, hash, 'stash'),
        revParse('HEAD')
    )
    expect(result).toEqual({ stashKept: false })

    const status = await page.evaluate(() => (window as unknown as { api: any }).api.status())
    expect(status.branch).toBe('from-tip')
    // The stash path would have reapplied everything unstaged; the same-tree fast path leaves the index untouched.
    expect(status.files.find((file: { path: string }) => file.path === 'shared.txt')?.staged).toBe('M')
    expect(await page.evaluate(() => (window as unknown as { api: any }).api.stashes())).toHaveLength(0)
})

test('creating a branch from a different tree still stashes and reapplies', async () => {
    resetToMain()
    fs.writeFileSync(path.join(repo, 'shared.txt'), 'same on both branches\nsecond local edit\n')

    const result = await page.evaluate(
        (hash: string) => (window as unknown as { api: any }).api.createBranch('from-other', true, hash, 'stash'),
        revParse('other')
    )
    expect(result).toEqual({ stashKept: false })

    const status = await page.evaluate(() => (window as unknown as { api: any }).api.status())
    expect(status.branch).toBe('from-other')
    expect(status.files.some((file: { path: string }) => file.path === 'shared.txt')).toBe(true)
    expect(fs.readFileSync(path.join(repo, 'shared.txt'), 'utf8')).toContain('second local edit')
    expect(fs.existsSync(path.join(repo, 'other.txt'))).toBe(true)
    expect(await page.evaluate(() => (window as unknown as { api: any }).api.stashes())).toHaveLength(0)
})
