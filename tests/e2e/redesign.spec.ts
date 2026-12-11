import { execFileSync } from 'node:child_process'

import { expect, test, type Page } from '@playwright/test'

import { loadFixtures } from './fixtures'
import { launchApp, type AppHandle } from './launch'

const fx = loadFixtures()

test.describe.configure({ mode: 'serial' })

let handle: AppHandle
let page: Page

function subjects(): string[] {
    return execFileSync('git', ['log', '--format=%s'], { cwd: fx.redesignRepo, encoding: 'utf8' }).trim().split('\n')
}

async function openFileMenuItem(file: string, item: string): Promise<void> {
    const scope = page.locator('.file-scope-btn')
    if (!(await page.locator('.file-row', { hasText: file }).first().isVisible())) await scope.click()
    await page.locator('.file-row', { hasText: file }).first().click({ button: 'right' })
    await page.locator('.file-context-menu-item', { hasText: item }).click()
}

test.beforeAll(async () => {
    handle = await launchApp([fx.redesignRepo])
    page = handle.page
    await expect(page.locator('.graph-row')).toHaveCount(4)
})

test.afterAll(async () => {
    await handle?.app.close()
})

test('file history shows the lane rail, line counts and both diff scopes', async () => {
    await openFileMenuItem('story.txt', 'View history')
    const view = page.locator('.history-view')
    await expect(view).toBeVisible()
    await expect(view.locator('.history-count-chip')).toHaveText('3 commits')

    const rows = view.locator('.history-row')
    await expect(rows).toHaveCount(3)
    await expect(rows.nth(0)).toHaveClass(/selected/)
    await expect(rows.nth(0).locator('.history-node')).toBeVisible()
    // Numbers from 4A, newest first: +1 −1, +3 −0, +5 −0.
    const counts = await rows.evaluateAll(list =>
        list.map(row => `${row.querySelector('.history-add')?.textContent} ${row.querySelector('.history-del')?.textContent}`)
    )
    expect(counts).toEqual(['+1 −1', '+3 −0', '+5 −0'])
    await expect(rows.nth(2).locator('.history-bar-add')).toHaveAttribute('style', /width: 100%/)

    // This commit: the reworded line, with its new line number.
    const added = view.locator('.history-diff-line.hd-add')
    await expect(added).toHaveCount(1)
    await expect(added.first()).toContainText('TWO')
    await expect(added.first().locator('.history-ln')).toHaveText('2')

    // vs working tree: nothing changed since HEAD's commit, but the first commit is behind every later edit.
    await view.getByRole('button', { name: 'vs working tree' }).click()
    await expect(view.locator('.history-diff .sidebar-empty')).toHaveText('No changes since this commit')
    await rows.nth(2).click()
    await expect(added).toHaveCount(4)
    await expect(view.locator('.history-diff-line.hd-del')).toContainText('two')

    await view.getByRole('button', { name: 'This commit' }).click()
    await expect(added).toHaveCount(5)
    await expect(view.locator('.history-diff-line.hd-del')).toHaveCount(0)

    await page.keyboard.press('Escape')
    await expect(view).toHaveCount(0)
})

test('blame shows the heat stripe, block initials and a hover card that reveals the commit', async () => {
    await openFileMenuItem('story.txt', 'Blame')
    const view = page.locator('.blame-view')
    await expect(view).toBeVisible()
    const lines = view.locator('.blame-line')
    await expect(lines).toHaveCount(8)

    // Oldest commit (line 1) is the coolest stripe, the newest (line 2, "TWO") the strongest.
    await expect(lines.nth(0).locator('.blame-heat')).toHaveClass(/heat-0/)
    await expect(lines.nth(1).locator('.blame-heat')).toHaveClass(/heat-3/)
    await expect(lines.nth(5).locator('.blame-heat')).toHaveClass(/heat-2/)

    // Initials + age only where a commit's block starts: lines 1, 2, 3 and 6.
    const starts = await lines.evaluateAll(list => list.map(line => line.classList.contains('block-start')))
    expect(starts).toEqual([true, true, true, false, false, true, false, false])
    await expect(lines.nth(1).locator('.blame-initials')).toHaveText('EU')
    await expect(lines.nth(1).locator('.blame-age')).toHaveText(/^\d+(mo|y)$/)
    await expect(lines.nth(3).locator('.blame-initials')).toHaveCount(0)

    await lines.nth(1).locator('.blame-gutter').hover()
    const card = view.locator('.blame-card')
    await expect(card).toBeVisible()
    await expect(card).toContainText('E2E User')
    await expect(card).toContainText('fix: reword line two')
    await expect(card.getByRole('button', { name: 'Copy hash' })).toBeVisible()
    await card.getByRole('button', { name: 'Show in graph' }).click()

    await expect(view).toHaveCount(0)
    await expect(page.locator('.graph-row.selected')).toContainText('fix: reword line two')
    await page.keyboard.press('Escape')
})

test('squash shows before/after cards with the combined stats', async () => {
    await page.locator('.graph-row').nth(2).click({ button: 'right' })
    await page.locator('.commit-menu-item', { hasText: 'Squash 3 commits' }).click()
    const dialog = page.locator('.squash-dialog')
    await expect(dialog).toBeVisible()
    await expect(dialog.locator('.prompt-from')).toContainText('main')

    const before = dialog.locator('.squash-before-list .squash-row')
    await expect(before).toHaveCount(3)
    await expect(before.first()).toContainText('docs: add notes')
    await expect(before.last()).toContainText('feat: extend story')
    await expect(dialog.locator('.squash-card.after')).toContainText('2 files · +5 −1')
    await expect(dialog.locator('.prompt-hint.ok')).toBeVisible()

    await dialog.locator('.squash-message').fill('chore: squashed')
    await expect(dialog.locator('.squash-card.after strong')).toHaveText('chore: squashed')
    await expect(dialog.locator('.squash-count')).toHaveText('15 / 72')

    await dialog.getByRole('button', { name: 'Cancel' }).click()
    await expect(dialog).toHaveCount(0)
    expect(subjects()).toHaveLength(4)
})

test('interactive rebase previews the result next to the plan, with no command shortcuts', async () => {
    await page
        .locator('.branch-row')
        .filter({ has: page.getByText('base', { exact: true }) })
        .click({ button: 'right' })
    await page.locator('.local-branch-menu-item', { hasText: 'onto this' }).click()
    const dialog = page.locator('.rebase-dialog')
    await expect(dialog).toBeVisible()

    const rows = dialog.locator('.rebase-plan-row')
    await expect(rows).toHaveCount(3)
    const chip = dialog.locator('.rebase-count-chip')
    await expect(chip).toHaveText('3 commits → 3')
    await expect(dialog.locator('.rebase-result-row:not(.base)')).toHaveCount(3)

    await rows.nth(1).locator('.rebase-command').selectOption('squash')
    await expect(chip).toHaveText('3 commits → 2')
    await expect(dialog.locator('.rebase-result-row.folded')).toContainText('2 commits → 1')

    await rows.nth(2).locator('.rebase-command').selectOption('drop')
    await expect(chip).toHaveText('3 commits → 1')

    // Letters no longer change a command.
    await expect(dialog.locator('.rebase-keys')).toHaveCount(0)
    await rows.nth(0).focus()
    await page.keyboard.press('d')
    await expect(rows.nth(0).locator('.rebase-command')).toHaveValue('pick')

    await dialog.getByRole('button', { name: 'Cancel' }).click()
    await expect(dialog).toHaveCount(0)
    expect(subjects()).toHaveLength(4)
})

test('reflog filters by kind and always shows Restore', async () => {
    await page.keyboard.press('Control+p')
    await page.locator('.palette-input').fill('reflog')
    await page.locator('.palette-item', { hasText: 'Reflog' }).click()
    const modal = page.locator('.reflog-modal')
    const rows = modal.locator('.reflog-row')
    await expect(rows).toHaveCount(6)
    await expect(rows.locator('.reflog-chip svg').first()).toBeVisible()

    await page.mouse.move(0, 0)
    const restore = rows.nth(1).locator('.reflog-restore')
    await expect(restore).toBeVisible()
    await expect(restore).toHaveCSS('opacity', '1')

    await modal.getByRole('button', { name: 'Checkouts' }).click()
    await expect(rows).toHaveCount(2)
    expect(await rows.evaluateAll(list => list.every(row => row.classList.contains('k-checkout')))).toBe(true)

    await modal.getByRole('button', { name: 'Commits' }).click()
    await expect(rows).toHaveCount(4)
    expect(await rows.evaluateAll(list => list.every(row => row.classList.contains('k-commit')))).toBe(true)

    await modal.locator('.commit-close-btn').click()
    await expect(modal).toHaveCount(0)
})

test("what's new lists versions and renders the notes as plain sections", async () => {
    const version = await page.evaluate(() => (window as unknown as { api: any }).api.getVersion())
    // The future release stays on this app's major line; the other line's release (Electron 1.x / Tauri 2.x) must never be listed.
    const major = Number.parseInt(version, 10)
    const future = `v${major}.99.0`
    // No network in e2e: answer the releases request from the renderer itself.
    await page.evaluate(([current, futureTag, otherLine]: string[]) => {
        const releases = [
            { tag_name: otherLine, name: `${otherLine} — Other app`, body: '## Core\n- Not ours', published_at: '2030-02-01T00:00:00Z' },
            { tag_name: futureTag, name: `${futureTag} — Future`, body: '## Core\n### Improvements\n- Later things', published_at: '2030-01-02T00:00:00Z' },
            {
                tag_name: `v${current}`,
                name: `v${current} — Installed`,
                body: '## Core\n### Improvements\n- Watch the **working tree**\n### Bugfixes\n- Fix the [stash](https://example.com) list\n## UI\n### Improvements\n- Round `chips`',
                published_at: '2026-11-20T00:00:00Z',
            },
        ]
        window.fetch = () => Promise.resolve(new Response(JSON.stringify(releases), { status: 200 }))
    }, [version, future, `v${major + 1}.0.0`])

    await page.keyboard.press('Control+,')
    await page.locator('.settings-link', { hasText: "What's new" }).click()
    const modal = page.locator('.changelog-modal')
    await expect(modal).toBeVisible()

    const versions = modal.locator('.changelog-version')
    await expect(versions).toHaveCount(2)
    await expect(versions.nth(0).locator('.changelog-badge')).toHaveText('new')
    await expect(versions.nth(1).locator('.changelog-badge')).toHaveText('installed')
    await expect(versions.nth(1)).toHaveClass(/active/)

    await expect(modal.locator('.changelog-head strong')).toHaveText(`v${version} — Installed`)
    await expect(modal.locator('.changelog-area')).toHaveText(['Core', 'UI'])
    await expect(modal.locator('.changelog-group li')).toHaveText(['Watch the working tree', 'Fix the stash list', 'Round chips'])
    await expect(modal.locator('.changelog-group.fix .changelog-kind')).toHaveText('Bugfixes')

    // No update check has found anything, so a newer release is notes only — no install button.
    await versions.nth(0).click()
    await expect(modal.locator('.changelog-head strong')).toHaveText(`${future} — Future`)
    await expect(modal.locator('.changelog-actions').getByRole('button', { name: 'Close', exact: true })).toBeVisible()
    await expect(modal.getByRole('button', { name: /Install|Download/ })).toHaveCount(0)

    await page.keyboard.press('Escape')
    await expect(modal).toHaveCount(0)
    await page.keyboard.press('Escape')
    await expect(page.locator('.tools-modal')).toHaveCount(0)
})

test('welcome screen offers open / clone cards with their shortcuts', async () => {
    await page.keyboard.press('Control+w')
    await page.locator('.confirm-dialog button', { hasText: 'Close repo' }).click()

    const empty = page.locator('.app-empty')
    await expect(empty).toBeVisible()
    const cards = empty.locator('.app-empty-card')
    await expect(cards).toHaveCount(2)
    await expect(cards.nth(0)).toContainText('Open from local')
    await expect(cards.nth(0).locator('kbd')).toHaveText('Ctrl+O')
    await expect(cards.nth(1)).toContainText('Clone from URL')
    await expect(cards.nth(1).locator('kbd')).toHaveText('Ctrl+N')
    await expect(empty.locator('.app-empty-hint')).toContainText('Ctrl+P')

    await cards.nth(1).click()
    await expect(page.locator('.clone-confirm')).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(page.locator('.clone-confirm')).toHaveCount(0)
})
