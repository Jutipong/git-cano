import { expect, test, type Page } from '@playwright/test'

import { loadFixtures } from './fixtures'
import { launchApp, type AppHandle } from './launch'

const fx = loadFixtures()

test.describe.configure({ mode: 'serial' })

let handle: AppHandle
let page: Page

test.beforeAll(async () => {
    handle = await launchApp([fx.commitViewRepo])
    page = handle.page
    await expect(page.locator('.graph-row').first()).toBeVisible()
})

test.afterAll(async () => {
    await handle?.app.close()
})

/** Hash of the commit whose subject is `subject`, read through the log IPC. */
function hashOf(subject: string): Promise<string> {
    return page.evaluate(async wanted => {
        const api = (window as unknown as { api: any }).api
        const log = await api.log(50)
        return log.find((c: any) => c.subject === wanted).hash as string
    }, subject)
}

function commitRow(subject: string) {
    return page.locator('.graph-row', { hasText: subject }).first()
}

function changedFiles() {
    return page.locator('.file-row')
}

test('commit details: one show call returns metadata, message, statuses and line counts', async () => {
    const [root, merge, last] = await Promise.all([hashOf('chore: root files'), hashOf('merge: side into main'), hashOf('chore: delete and rewrite')])
    const result = await page.evaluate(
        async hashes => {
            const api = (window as unknown as { api: any }).api
            const pick = (d: any) => ({
                hash: d.hash,
                author: d.author,
                email: d.email,
                parents: d.parents.length,
                message: d.message,
                files: d.files,
            })
            return {
                root: pick(await api.commitDetails(hashes.root)),
                merge: pick(await api.commitDetails(hashes.merge)),
                last: pick(await api.commitDetails(hashes.last)),
            }
        },
        { root, merge, last }
    )

    // Root commit: everything is an add against the empty tree; the binary file has no line counts.
    expect(result.root).toMatchObject({ hash: root, author: 'E2E User', email: 'e2e@example.com', parents: 0, message: 'chore: root files' })
    expect(result.root.files).toEqual([
        { path: 'a.txt', status: 'A', additions: 2, deletions: 0 },
        { path: 'blob.bin', status: 'A', additions: 0, deletions: 0 },
        { path: 'img.png', status: 'A', additions: 0, deletions: 0 },
        { path: 'old.txt', status: 'A', additions: 1, deletions: 0 },
    ])

    // Merge commit: diffed against its first parent only, so only the merged-in side.txt shows.
    expect(result.merge).toMatchObject({ parents: 2, message: 'merge: side into main' })
    expect(result.merge.files).toEqual([{ path: 'side.txt', status: 'A', additions: 1, deletions: 0 }])

    // Deletes stay plain D rows (no rename pairing) next to the modified files.
    expect(result.last.files).toEqual([
        { path: 'a.txt', status: 'M', additions: 2, deletions: 1 },
        { path: 'blob.bin', status: 'M', additions: 0, deletions: 0 },
        { path: 'img.png', status: 'D', additions: 0, deletions: 0 },
        { path: 'old.txt', status: 'D', additions: 0, deletions: 1 },
    ])
})

test('commit file diff carries its meta: image, binary, deleted and text files', async () => {
    const [root, merge, last] = await Promise.all([hashOf('chore: root files'), hashOf('merge: side into main'), hashOf('chore: delete and rewrite')])
    const result = await page.evaluate(
        async hashes => {
            const api = (window as unknown as { api: any }).api
            const view = async (hash: string, file: string) => {
                const { lines, meta } = await api.getCommitFileDiffWithMeta(hash, file)
                return { meta, types: lines.map((l: any) => l.type), texts: lines.map((l: any) => l.text) }
            }
            return {
                addedImage: await view(hashes.root, 'img.png'),
                deletedImage: await view(hashes.last, 'img.png'),
                binary: await view(hashes.last, 'blob.bin'),
                text: await view(hashes.last, 'a.txt'),
                mergeSide: await view(hashes.merge, 'side.txt'),
                // Untouched by the merge relative to its first parent: falls back to the whole-file snapshot.
                unchanged: await view(hashes.merge, 'a.txt'),
                legacyLines: await api.commitFileDiff(hashes.last, 'a.txt'),
            }
        },
        { root, merge, last }
    )

    expect(result.addedImage.meta).toEqual({ binary: true, image: true })
    expect(result.deletedImage.meta).toEqual({ binary: false, image: false })
    expect(result.binary.meta).toEqual({ binary: true, image: false })
    expect(result.text.meta).toEqual({ binary: false, image: false })
    expect(result.text.texts).toEqual(expect.arrayContaining(['-two', '+TWO', '+three']))
    expect(result.mergeSide.texts).toEqual(expect.arrayContaining(['+side']))
    expect(result.unchanged.meta).toEqual({ binary: false, image: false })
    expect(result.unchanged.types).not.toContain('add')
    expect(result.unchanged.texts).toEqual(expect.arrayContaining([' one', ' two']))
    // File history's `commitFileDiff` still returns the same rows on their own.
    expect(result.legacyLines.map((l: any) => l.text)).toEqual(result.text.texts)
})

test('a non-ASCII file name comes back unquoted, and its diff loads by that name', async () => {
    const hash = await hashOf('feat: thai file name')
    const result = await page.evaluate(async commitHash => {
        const api = (window as unknown as { api: any }).api
        const details = await api.commitDetails(commitHash)
        const { lines } = await api.getCommitFileDiffWithMeta(commitHash, 'ภาษาไทย.txt')
        return { files: details.files, texts: lines.map((l: any) => l.text) }
    }, hash)
    expect(result.files).toEqual([{ path: 'ภาษาไทย.txt', status: 'A', additions: 1, deletions: 0 }])
    expect(result.texts).toEqual(expect.arrayContaining(['+สวัสดี']))
})

test('selecting commits fills the Changes panel; revisiting one shows it again', async () => {
    await commitRow('chore: delete and rewrite').click()
    await expect(changedFiles()).toHaveCount(4)
    await expect(changedFiles().filter({ hasText: 'old.txt' })).toBeVisible()

    await commitRow('merge: side into main').click()
    await expect(changedFiles()).toHaveCount(1)
    await expect(changedFiles().first()).toContainText('side.txt')

    await commitRow('chore: delete and rewrite').click()
    await expect(changedFiles()).toHaveCount(4)
    await expect(changedFiles().filter({ hasText: 'img.png' })).toBeVisible()
})

test('deleted commit files offer no reveal in the file manager', async () => {
    await commitRow('chore: delete and rewrite').click()
    await expect(changedFiles()).toHaveCount(4)
    await changedFiles().filter({ hasText: 'old.txt' }).click({ button: 'right' })
    await expect(page.locator('.file-context-menu')).toBeVisible()
    await expect(page.locator('.file-context-menu-item', { hasText: /Reveal in Finder|Show in Explorer/ })).toHaveCount(0)
    await page.keyboard.press('Escape')
    await expect(page.locator('.file-context-menu')).toHaveCount(0)
})

test('holding the arrow key through the graph lands on the last commit reached', async () => {
    const graph = page.locator('.graph-scroll')
    await commitRow('chore: delete and rewrite').click()
    await graph.focus()
    // No waits between presses: the selection outruns git, and the panel must still settle on the final row.
    await page.keyboard.press('End')
    await page.keyboard.press('Home')
    await page.keyboard.press('ArrowDown')
    await page.keyboard.press('End')
    await expect(page.locator('.graph-row[aria-selected="true"]')).toContainText('chore: root files')
    await expect(changedFiles()).toHaveCount(4)
    await expect(changedFiles().filter({ hasText: 'a.txt' })).toBeVisible()
    await expect(changedFiles().filter({ hasText: 'side.txt' })).toHaveCount(0)
})

test('DiffView renders the meta it gets with the diff', async () => {
    await commitRow('chore: delete and rewrite').click()
    await changedFiles().filter({ hasText: 'blob.bin' }).click()
    await expect(page.locator('.diff-empty', { hasText: 'Binary file differs' })).toBeVisible()

    await changedFiles().filter({ hasText: 'a.txt' }).click()
    await expect(page.locator('.diff-empty', { hasText: 'Binary file differs' })).toHaveCount(0)
    await expect(page.locator('.diff-body')).toContainText('TWO')

    // The diff card floats over the graph; close it before picking another commit.
    await page.keyboard.press('Escape')
    await expect(page.locator('.diff-body')).toHaveCount(0)
    await commitRow('chore: root files').click()
    await changedFiles().filter({ hasText: 'img.png' }).click()
    await expect(page.locator('.image-diff')).toBeVisible()
    await expect(page.locator('.image-diff img')).toHaveCount(1)
})
