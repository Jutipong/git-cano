import { expect, test, type Page } from '@playwright/test'

import { loadFixtures } from './fixtures'
import { launchApp, mainProcessBytes, type AppHandle } from './launch'

const fx = loadFixtures()

test.describe.configure({ mode: 'serial' })

let handle: AppHandle
let page: Page

/** Escape closes the topmost overlay/selection — enough presses land on the workdir Changes panel. */
async function clearSelection(): Promise<void> {
    // oxlint-disable no-await-in-loop -- each press closes the next overlay layer
    for (let i = 0; i < 4; i++) {
        await page.keyboard.press('Escape')
        await page.waitForTimeout(80)
    }
    // oxlint-enable no-await-in-loop
}

test.beforeAll(async () => {
    handle = await launchApp([fx.mainRepo, ...fx.extraRepos.slice(0, 6)])
    page = handle.page
})

test.afterAll(async () => {
    await handle?.app.close()
})

test('boot: seeded workspace opens every repo tab', async () => {
    await expect(page.locator('.repo-tab')).toHaveCount(7)
    await expect(page.locator('.graph-row').first()).toBeVisible()
    expect((await page.locator('.repo-tab-name').allTextContents())[0]).toBe('main-repo')
})

test('commit:details ships files/message but no diff payload', async () => {
    const result = await page.evaluate(async () => {
        const api = (window as unknown as { api: any }).api
        const log = await api.log(200)
        const big = log.find((c: any) => c.subject === 'feat: big commit')
        const details = await api.commitDetails(big.hash)
        return {
            hasDiff: 'diff' in details,
            fileCount: details.files.length,
            message: details.message,
        }
    })
    expect(result.hasDiff).toBe(false)
    expect(result.fileCount).toBe(1)
    expect(result.message).toContain('feat: big commit')
})

test('log ships hasBody marker only; popover loads the body lazily', async () => {
    const result = await page.evaluate(async () => {
        const api = (window as unknown as { api: any }).api
        const log = await api.log(200)
        const withBody = log.find((c: any) => c.subject === 'feat: add notes')
        const withoutBody = log.find((c: any) => c.subject === 'chore: no body commit')
        const solo = await api.logSolo('main', 50)
        const soloWithBody = solo.find((c: any) => c.subject === 'feat: add notes')
        return {
            withHasBody: withBody.hasBody === true,
            withBodyProp: 'body' in withBody,
            withoutHasBody: withoutBody.hasBody ?? null,
            withoutBodyProp: 'body' in withoutBody,
            soloHasBody: soloWithBody?.hasBody === true,
        }
    })
    expect(result.withHasBody).toBe(true)
    expect(result.withBodyProp).toBe(false)
    expect(result.withoutHasBody).toBeNull()
    expect(result.withoutBodyProp).toBe(false)
    expect(result.soloHasBody).toBe(true)

    const row = page.locator('.graph-row', { hasText: 'feat: add notes' }).first()
    await row.locator('.msg-toggle').click()
    await expect(row.locator('.cmp-message')).toContainText('Body line two')
    await expect(row.locator('.cmp-message')).toContainText('Body line three')
    await expect(page.locator('.graph-row', { hasText: 'chore: no body commit' }).first().locator('.msg-toggle')).toHaveCount(0)
})

test('commit:body is repo-pinned (unknown repo errors)', async () => {
    const result = await page.evaluate(
        async ({ main }: { main: string }) => {
            const api = (window as unknown as { api: any }).api
            const log = await api.log(200)
            const commit = log.find((c: any) => c.subject === 'feat: add notes')
            const body = await api.commitBody(commit.hash, main)
            let error = ''
            try {
                await api.commitBody(commit.hash, `${main}-not-open`)
            } catch (e) {
                error = String(e)
            }
            return { body, error }
        },
        { main: fx.mainRepo }
    )
    expect(result.body).toContain('Body line two')
    expect(result.error).toContain('is not open')
})

test('logCache/branchCache are MRU-bounded and touch on read', async () => {
    const paths = [fx.mainRepo, ...fx.extraRepos.slice(0, 6)]
    const result = await page.evaluate(
        async ({ paths, extra7 }: { paths: string[]; extra7: string }) => {
            const api = (window as unknown as { api: any }).api
            // oxlint-disable no-await-in-loop -- the cache order is what this test asserts
            for (const p of paths) {
                await api.setActiveRepo(p)
                await api.log(10)
                await api.branches()
            }
            // oxlint-enable no-await-in-loop
            await api.setActiveRepo(paths[0])
            const mainCached = await api.logCached(10)
            const mainBranches = await api.branchesCached()
            await api.setActiveRepo(paths[1])
            const extra1Cached = await api.logCached(10) // reading touches the entry (MRU)
            await api.openPath(extra7)
            await api.setActiveRepo(extra7)
            await api.log(10) // 7th entry → evicts the oldest (extra-2, since extra-1 was touched)
            await api.setActiveRepo(paths[2])
            const extra2Cached = await api.logCached(10)
            await api.setActiveRepo(paths[1])
            const extra1StillCached = await api.logCached(10)
            await api.setActiveRepo(paths[0])
            return {
                mainEvicted: mainCached === null,
                mainBranchesEvicted: mainBranches === null,
                extra1Cached: extra1Cached !== null,
                extra2Evicted: extra2Cached === null,
                extra1StillCached: extra1StillCached !== null,
            }
        },
        { paths, extra7: fx.extraRepos[6] }
    )
    expect(result).toEqual({
        mainEvicted: true,
        mainBranchesEvicted: true,
        extra1Cached: true,
        extra2Evicted: true,
        extra1StillCached: true,
    })
})

test('diff payloads are capped at 20k lines with a marker', async () => {
    const result = await page.evaluate(async () => {
        const api = (window as unknown as { api: any }).api
        const untracked = await api.diff('untracked-big.txt', false)
        const entireFile = await api.diff('large-tracked.txt', false, 999999)
        return {
            untrackedLength: untracked.length,
            untrackedLast: untracked[untracked.length - 1].text,
            entireLength: entireFile.length,
            entireLast: entireFile[entireFile.length - 1].text,
        }
    })
    expect(result.untrackedLength).toBe(20_001)
    expect(result.untrackedLast).toContain('truncated')
    expect(result.entireLength).toBe(20_001)
    expect(result.entireLast).toContain('truncated')
})

test('image diff renders blob URLs and revokes them on switch', async () => {
    await clearSelection()
    await page.locator('.file-row', { hasText: 'img.png' }).first().click()
    await expect(page.locator('.image-diff')).toBeVisible()
    const images = await page
        .locator('.image-diff img')
        .evaluateAll(imgs => imgs.map(img => ({ src: (img as HTMLImageElement).src, width: (img as HTMLImageElement).naturalWidth })))
    expect(images).toHaveLength(2)
    expect(images[0]!.src.startsWith('blob:')).toBe(true)
    expect(images[1]!.src.startsWith('blob:')).toBe(true)
    expect(images[0]!.width).toBeGreaterThan(0)
    expect(images[1]!.width).toBeGreaterThan(0)

    const before = await page.evaluate(() => (window as unknown as { __revokes: number }).__revokes)
    await page.locator('.file-row', { hasText: 'mixed.txt' }).first().click()
    await expect(page.locator('.diff-view .diff-line').first()).toBeVisible()
    const after = await page.evaluate(() => (window as unknown as { __revokes: number }).__revokes)
    expect(after - before).toBeGreaterThanOrEqual(2)
})

test('large untracked file renders the truncation marker and a minimap', async () => {
    await page.locator('.file-row', { hasText: 'untracked-big.txt' }).first().click()
    await expect(page.locator('.diff-header strong')).toHaveText('untracked-big.txt')
    await expect(page.locator('.diff-line, .split-hunk-separator').first()).toBeVisible()

    const scrollBottom = async (): Promise<void> => {
        // oxlint-disable no-await-in-loop -- the virtual height settles between attempts
        for (let i = 0; i < 4; i++) {
            await page.locator('.diff-body').evaluate(el => {
                el.scrollTop = el.scrollHeight
            })
            await page.waitForTimeout(150)
        }
        // oxlint-enable no-await-in-loop
    }

    // Split mode: the truncation marker renders as a full-width separator (once per pane).
    await page.locator('.segmented-btn[title="Side-by-side view"]').click()
    await scrollBottom()
    await expect(page.locator('.split-hunk-separator', { hasText: 'truncated' }).first()).toBeVisible()

    // Inline mode: the same marker renders as a meta row.
    await page.locator('.segmented-btn[title="Inline (unified) view"]').click()
    await scrollBottom()
    await expect(page.locator('.diff-line.meta').last()).toContainText('truncated')
    await expect(page.locator('.diff-minimap')).toBeVisible()
})

test('split view renders from the segment plan with working navigation', async () => {
    await page.locator('.file-row', { hasText: 'mixed.txt' }).first().click()
    await expect(page.locator('.diff-view .diff-line').first()).toBeVisible()
    await page.locator('.segmented-btn[title="Side-by-side view"]').click()
    await expect(page.locator('.split-pane.left .diff-line').first()).toBeVisible()
    await expect(page.locator('.split-pane.right .diff-line').first()).toBeVisible()

    // Uneven del/add block must produce a blank pad row on one side.
    await expect(page.locator('.split-pane.left .diff-line.blank, .split-pane.right .diff-line.blank').first()).toBeVisible()

    // Per-pane full-width toggle: the other pane is hidden until the button is pressed again.
    const leftFull = page.locator('.split-pane-btn[data-side="left"][data-action="full"]')
    await leftFull.click()
    await expect(page.locator('.split-pane.right')).toBeHidden()
    await expect(page.locator('.split-pane.left')).toBeVisible()
    await leftFull.click()
    await expect(page.locator('.split-pane.right')).toBeVisible()

    // Copy all hands the new side to the clipboard and confirms with a toast.
    await page.locator('.split-pane-btn[data-side="right"][data-action="copy"]').click()
    await expect(page.locator('.toast').filter({ hasText: 'Copied new code' })).toBeVisible()

    const changeCounter = page.locator('.diff-nav[title="Navigate between changes"] .diff-nav-counter')
    await expect(changeCounter).toHaveText(/^1\/\d+$/)
    await page.locator('.diff-nav[title="Navigate between changes"] button[title="Next change"]').click()
    await expect(changeCounter).toHaveText(/^2\/\d+$/)

    await page.locator('.diff-search-input').fill('MAGIC_TOKEN')
    await page.locator('.diff-search-input').press('Enter')
    await expect(page.locator('.diff-line.search-current')).toHaveCount(1)

    await page.locator('.segmented-btn[title="Inline (unified) view"]').click()
    await expect(page.locator('.diff-body .diff-line').first()).toBeVisible()
})

test('compare view lists each side on its own and links the blocks in the gutter', async () => {
    await page.locator('.file-row', { hasText: 'mixed.txt' }).first().click()
    await expect(page.locator('.diff-view .diff-line').first()).toBeVisible()
    await page.locator('.segmented-btn[title="Compare view — linked change blocks"]').click()
    await expect(page.locator('.diff-body.compare .split-pane.left .diff-line').first()).toBeVisible()
    await expect(page.locator('.diff-body.compare .split-pane.right .diff-line').first()).toBeVisible()

    // No padding rows: the uneven block that pads split view stays unpadded here.
    await expect(page.locator('.diff-body.compare .diff-line.blank')).toHaveCount(0)
    expect(await page.locator('.compare-ribbon').count()).toBeGreaterThan(0)
    await expect(page.locator('.diff-pane-head.left .diff-pane-rev')).toHaveText('Index')
    await expect(page.locator('.diff-pane-head.right .diff-pane-rev')).toHaveText('Working tree')

    // Full width hides the other pane and the gutter until pressed again.
    const rightFull = page.locator('.split-pane-btn[data-side="right"][data-action="full"]')
    await rightFull.click()
    await expect(page.locator('.diff-body.compare .split-pane.left')).toBeHidden()
    await expect(page.locator('.compare-gutter')).toBeHidden()
    await rightFull.click()
    await expect(page.locator('.compare-gutter')).toBeVisible()

    const changeCounter = page.locator('.diff-nav[title="Navigate between changes"] .diff-nav-counter')
    await expect(changeCounter).toHaveText(/^1\/\d+$/)
    await page.locator('.diff-nav[title="Navigate between changes"] button[title="Next change"]').click()
    await expect(changeCounter).toHaveText(/^2\/\d+$/)
    // The highlight follows the pointer, not the counter: nothing is lit until a changed row is hovered.
    await expect(page.locator('.compare-ribbon.hovered')).toHaveCount(0)
    await page.locator('.diff-body.compare .split-pane.right .diff-line.add').first().hover()
    await expect(page.locator('.compare-ribbon.hovered')).toHaveCount(1)
    // The hovered block's band lights up on both panes.
    await expect(page.locator('.pane-frame.left .compare-wash.hovered:not(.empty)')).toHaveCount(1)
    await expect(page.locator('.pane-frame.right .compare-wash.hovered:not(.empty)')).toHaveCount(1)
    await page.locator('.diff-toolbar').hover()
    await expect(page.locator('.compare-ribbon.hovered')).toHaveCount(0)
    await expect(page.locator('.compare-wash.hovered')).toHaveCount(0)

    await page.locator('.diff-search-input').fill('MAGIC_TOKEN')
    await page.locator('.diff-search-input').press('Enter')
    await expect(page.locator('.diff-line.search-current').first()).toBeVisible()

    await page.locator('.diff-search-input').fill('')
    await page.locator('.segmented-btn[title="Inline (unified) view"]').click()
    await expect(page.locator('.diff-body .diff-line').first()).toBeVisible()
})

/* Design B margins, shared by inline, split and compare: 8px before the line numbers, 12px after the code, 4px above the first row
   and 8px below the last (below the pane's horizontal scrollbar). Measured from the rendered boxes. */
const DIFF_MODE_TITLES = {
    inline: 'Inline (unified) view',
    split: 'Side-by-side view',
    compare: 'Compare view — linked change blocks',
} as const

async function showDiffMode(mode: keyof typeof DIFF_MODE_TITLES): Promise<void> {
    await page.locator(`.segmented-btn[title="${DIFF_MODE_TITLES[mode]}"]`).click()
    await expect(page.locator('.diff-body .diff-line').first()).toBeVisible()
}

async function scrollDiffBody(to: 'top' | 'bottom'): Promise<void> {
    // oxlint-disable no-await-in-loop -- the virtual height settles between attempts
    for (let i = 0; i < 4; i++) {
        await page.locator('.diff-body').evaluate((el, edge) => {
            el.scrollTop = edge === 'top' ? 0 : el.scrollHeight
        }, to)
        await page.waitForTimeout(150)
    }
    // oxlint-enable no-await-in-loop
}

/** Left/right/top room around a pane's rows: from the pane's container (its frame's padding box, or the inline body) to the rows. */
function paneMargins(side: 'inline' | 'left' | 'right') {
    return page.evaluate(paneSide => {
        const body = document.querySelector<HTMLElement>('.diff-body')!
        const pane = paneSide === 'inline' ? body : document.querySelector<HTMLElement>(`.split-pane.${paneSide}`)!
        const box = paneSide === 'inline' ? body : document.querySelector<HTMLElement>(`.pane-frame.${paneSide}`)!
        const boxRect = box.getBoundingClientRect()
        const innerLeft = boxRect.left + box.clientLeft
        // clientWidth is a rounded integer, so on a fractional-width box (split panes at a 1400px viewport) adding it to the
        // exact left edge overshoots by half a pixel. Step in from the exact right edge instead: offsetWidth - clientLeft -
        // clientWidth is the right border plus any scrollbar, both whole pixels.
        const innerRight = boxRect.right - (box.offsetWidth - box.clientLeft - box.clientWidth)
        const row = pane.querySelector<HTMLElement>('.diff-line')!
        const rowRect = row.getBoundingClientRect()
        const lineNumberRect = row.querySelector<HTMLElement>('.ln')!.getBoundingClientRect()
        const codeRight = paneSide === 'inline' ? rowRect.right : pane.getBoundingClientRect().right
        return {
            left: Math.round(lineNumberRect.left - innerLeft),
            right: Math.round(innerRight - codeRight),
            top: Math.round(rowRect.top - body.getBoundingClientRect().top),
        }
    }, side)
}

/** Room between the last row and the bottom of the visible area, after the body is scrolled to the end. */
function bottomMargins(side: 'inline' | 'left' | 'right') {
    return page.evaluate(paneSide => {
        const body = document.querySelector<HTMLElement>('.diff-body')!
        const bodyBottom = body.getBoundingClientRect().top + body.clientHeight
        if (paneSide === 'inline') {
            const rows = body.querySelectorAll<HTMLElement>('.diff-line')
            return { belowRows: bodyBottom - rows[rows.length - 1]!.getBoundingClientRect().bottom, belowPane: 0 }
        }
        const pane = document.querySelector<HTMLElement>(`.split-pane.${paneSide}`)!
        const paneRect = pane.getBoundingClientRect()
        const lastRow = pane.querySelector<HTMLElement>('.split-pane-content')!.lastElementChild!.getBoundingClientRect()
        // Rows end at the pane's content edge (above its horizontal scrollbar); the room is either below the rows inside the pane
        // (compare: the stage is viewport tall) or below the pane in its frame (split).
        return {
            belowRows: paneRect.top + pane.clientHeight - lastRow.bottom,
            belowPane: bodyBottom - paneRect.bottom,
        }
    }, side)
}

test('inline, split and compare share the same margins around the code', async () => {
    await page.locator('.file-row', { hasText: 'mixed.txt' }).first().click()
    await expect(page.locator('.diff-view .diff-line').first()).toBeVisible()

    await showDiffMode('inline')
    await scrollDiffBody('top')
    expect(await paneMargins('inline')).toEqual({ left: 8, right: 12, top: 4 })
    // The first line-number column paints the 8px strip beside it, so code scrolled sideways never shows there.
    const lineNumberShadow = await page
        .locator('.diff-body .diff-line .ln')
        .first()
        .evaluate(el => getComputedStyle(el).boxShadow)
    expect(lineNumberShadow).toContain('-8px 0px 0px')

    // Split/compare panes are a half-width each, so their right edge can sit on a half pixel and round
    // the 12px margin to 13 — the same ±1px snap tolerance the bottom-room checks below use.
    const expectPaneMargins = async (side: 'left' | 'right') => {
        const margins = await paneMargins(side)
        expect(margins.left).toBe(8)
        expect(Math.abs(margins.right - 12)).toBeLessThanOrEqual(1)
        expect(margins.top).toBe(4)
    }

    await showDiffMode('split')
    await scrollDiffBody('top')
    await expectPaneMargins('left')
    await expectPaneMargins('right')

    await showDiffMode('compare')
    await scrollDiffBody('top')
    await expectPaneMargins('left')
    await expectPaneMargins('right')

    await showDiffMode('inline')
})

test('the pane heads line up with the panes, the gutter and the minimap', async () => {
    // A file long enough to scroll, so the minimap shows.
    await page.locator('.file-row', { hasText: 'untracked-big.txt' }).first().click()
    await expect(page.locator('.diff-header strong')).toHaveText('untracked-big.txt')

    const edges = () =>
        page.evaluate(() => {
            const rect = (selector: string) => document.querySelector<HTMLElement>(selector)?.getBoundingClientRect()
            const round = (value: number | undefined) => (value === undefined ? null : Math.round(value))
            const leftHead = rect('.diff-pane-head.left')!
            const rightHead = rect('.diff-pane-head.right')!
            const leftTag = rect('.diff-pane-head.left .diff-pane-tag')!
            // Compare draws the gutter's two lines over the heads' gap with the right head's ::before (anchored `right: 100%`).
            const gap = getComputedStyle(document.querySelector('.diff-pane-head.right')!, '::before')
            const gapBorders = Number.parseFloat(gap.borderLeftWidth) + Number.parseFloat(gap.borderRightWidth)
            const gapWidth = Number.parseFloat(gap.width) + (gap.boxSizing === 'border-box' ? 0 : gapBorders)
            return {
                headGap: gap.content === 'none' ? null : [round(rightHead.left - gapWidth), round(rightHead.left)],
                leftHead: [round(leftHead.left), round(leftHead.right)],
                rightHead: [round(rightHead.left), round(rightHead.right)],
                leftFrame: [round(rect('.pane-frame.left')!.left), round(rect('.pane-frame.left')!.right)],
                rightFrame: [round(rect('.pane-frame.right')!.left), round(rect('.pane-frame.right')!.right)],
                gutter: [round(rect('.compare-gutter')?.left), round(rect('.compare-gutter')?.right)],
                minimapLeft: round(rect('.diff-minimap')?.left),
                tagInset: round(leftTag.left - leftHead.left),
            }
        })

    await showDiffMode('split')
    await expect(page.locator('.diff-minimap')).toBeVisible()
    const split = await edges()
    expect(split.leftHead).toEqual(split.leftFrame)
    expect(split.rightHead).toEqual(split.rightFrame)
    expect(split.rightFrame[1]).toBe(split.minimapLeft)
    expect(split.tagInset).toBe(16)

    await showDiffMode('compare')
    await expect(page.locator('.diff-minimap')).toBeVisible()
    const compare = await edges()
    expect(compare.leftHead).toEqual(compare.leftFrame)
    expect(compare.rightHead).toEqual(compare.rightFrame)
    expect(compare.gutter).toEqual([compare.leftFrame[1], compare.rightFrame[0]])
    expect(compare.gutter[1]! - compare.gutter[0]!).toBe(48)
    expect(compare.headGap).toEqual(compare.gutter)
    expect(compare.rightFrame[1]).toBe(compare.minimapLeft)
    expect(compare.tagInset).toBe(16)

    await showDiffMode('inline')
})

test('compare draws flat panes with a divided gutter and bands that meet it', async () => {
    await page.locator('.file-row', { hasText: 'mixed.txt' }).first().click()
    await expect(page.locator('.diff-view .diff-line').first()).toBeVisible()
    await showDiffMode('compare')

    const chrome = await page.evaluate(() => {
        const style = (selector: string) => getComputedStyle(document.querySelector(selector)!)
        // A 1px border snaps to whole device pixels (0.8px at 125% scaling), so only its presence is checked.
        const hasBorder = (width: string) => Number.parseFloat(width) > 0
        const frame = style('.pane-frame.left')
        const gutter = style('.compare-gutter')
        const minimap = style('.diff-minimap')
        return {
            frameBorder: hasBorder(frame.borderTopWidth),
            frameRadius: frame.borderTopLeftRadius,
            gutterBorders: [hasBorder(gutter.borderLeftWidth), hasBorder(gutter.borderRightWidth)],
            minimapBorderLeft: hasBorder(minimap.borderLeftWidth),
            minimapRadius: minimap.borderTopLeftRadius,
        }
    })
    expect(chrome).toEqual({
        frameBorder: false,
        frameRadius: '0px',
        gutterBorders: [true, true],
        minimapBorderLeft: true,
        minimapRadius: '0px',
    })

    // The change bands cover each frame edge to edge, so they meet the gutter ribbon with no seam.
    const bands = await page.evaluate(() =>
        ['left', 'right'].map(side => {
            const frame = document.querySelector(`.pane-frame.${side}`)!.getBoundingClientRect()
            const band = document.querySelector(`.pane-frame.${side} .compare-wash`)!.getBoundingClientRect()
            // `|| 0` folds the -0 a subpixel offset rounds to.
            return { left: Math.round(band.left - frame.left) || 0, right: Math.round(band.right - frame.right) || 0 }
        })
    )
    expect(bands).toEqual([
        { left: 0, right: 0 },
        { left: 0, right: 0 },
    ])

    await showDiffMode('inline')
})

test('the last row keeps 8px of room at the end of a long file in every mode', async () => {
    // Scroll offsets snap to device pixels (0.8px at 125% scaling), so each room may be off by up to one device pixel.
    const expectRoom = (actual: number, expected: number) => expect(Math.abs(actual - expected)).toBeLessThanOrEqual(1)
    await page.locator('.file-row', { hasText: 'untracked-big.txt' }).first().click()
    await expect(page.locator('.diff-header strong')).toHaveText('untracked-big.txt')

    await showDiffMode('inline')
    await scrollDiffBody('bottom')
    expectRoom((await bottomMargins('inline')).belowRows, 8)

    await showDiffMode('split')
    await scrollDiffBody('bottom')
    const split = await bottomMargins('right')
    expectRoom(split.belowRows, 0)
    expectRoom(split.belowPane, 8)

    await showDiffMode('compare')
    await scrollDiffBody('bottom')
    const compare = await bottomMargins('right')
    expectRoom(compare.belowRows, 8)
    expectRoom(compare.belowPane, 0)

    await scrollDiffBody('top')
    await showDiffMode('inline')
})

test('diff/hunk header rows are hidden by default and come back with the Headers toggle', async () => {
    await page.locator('.file-row', { hasText: 'mixed.txt' }).first().click()
    await page.locator('.segmented-btn[title="Inline (unified) view"]').click()
    await expect(page.locator('.diff-line.add').first()).toBeVisible()
    await expect(page.locator('.diff-line.hunk')).toHaveCount(0)
    await expect(page.locator('.diff-line.meta', { hasText: 'diff --git' })).toHaveCount(0)
    // With the @@ row hidden, the inline stage button sits on the hunk's first changed line.
    await expect(page.locator(':is(.diff-line.add, .diff-line.del) .hunk-action').first()).toBeVisible()

    await page.locator('.segmented-btn[title="Show diff and hunk headers"]').click()
    await expect(page.locator('.diff-line.hunk .hunk-action').first()).toBeVisible()
    await page.locator('.segmented-btn[title="Compare view — linked change blocks"]').click()
    await expect(page.locator('.diff-body.compare .split-hunk-separator').first()).toBeVisible()

    await page.locator('.segmented-btn[title="Hide diff and hunk headers"]').click()
    await expect(page.locator('.diff-body.compare .split-hunk-separator')).toHaveCount(0)
    await page.locator('.segmented-btn[title="Inline (unified) view"]').click()
})

test('hidden-lines dividers, wrap and hide whitespace', async () => {
    await page.locator('.file-row', { hasText: 'layout.txt' }).first().click()
    await page.locator('.segmented-btn[title="Inline (unified) view"]').click()
    // With the @@ rows hidden, each hunk opens on a divider naming the unchanged lines git left out.
    await expect(page.locator('.diff-line.gap-before pre[data-gap="⋯ 1 unchanged line"]')).toHaveCount(1)
    await expect(page.locator('.diff-line.gap-before pre[data-gap="⋯ 18 unchanged lines"]')).toHaveCount(1)

    const longRow = page.locator('.diff-line.add', { hasText: 'line 30 changed' })
    await page.locator('.segmented-btn[title="Wrap long lines"]').click()
    await expect.poll(async () => (await longRow.boundingBox())?.height ?? 0).toBeGreaterThan(60)
    await page.locator('.segmented-btn[title="Stop wrapping long lines"]').click()
    await expect.poll(async () => (await longRow.boundingBox())?.height ?? 0).toBeLessThan(30)

    await expect(page.locator('.diff-line.add')).toHaveCount(3)
    await expect(page.locator('.hunk-action').first()).toBeVisible()
    await page.locator('.segmented-btn[title^="Hide whitespace changes"]').click()
    // The indent-only edit on line 35 drops out, and hunk staging is off (a -w hunk does not match the real patch).
    await expect(page.locator('.diff-line.add')).toHaveCount(2)
    await expect(page.locator('.hunk-action')).toHaveCount(0)
    await page.locator('.segmented-btn[title="Show whitespace changes"]').click()
    await expect(page.locator('.diff-line.add')).toHaveCount(3)

    // Compare: jumping with the change counter flashes the target block once.
    await page.locator('.segmented-btn[title="Compare view — linked change blocks"]').click()
    await page.locator('.diff-nav[title="Navigate between changes"] button[title="Next change"]').click()
    await expect(page.locator('.compare-ribbon.flash')).toHaveCount(1)
    await expect(page.locator('.compare-ribbon.flash')).toHaveCount(0)
    await page.locator('.segmented-btn[title="Inline (unified) view"]').click()
})

test('tokenizer state carries across rendered diff rows', async () => {
    await clearSelection()
    await page.locator('.file-row', { hasText: 'state.js' }).first().click()
    await expect(page.locator('.diff-view')).toBeVisible()
    await page.locator('.segmented-btn[title="Inline (unified) view"]').click()
    const middle = page.locator('.diff-line.ctx', { hasText: 'middle line inside comment' })
    await expect(middle).toBeVisible()
    await expect(middle.locator('.tok-comment')).toHaveCount(1)
})

test('blame lens still resolves authorship', async () => {
    await page.locator('.file-row', { hasText: 'mixed.txt' }).first().click()
    // A committed context line (the added lines are uncommitted in the worktree and blame as such).
    const committedLine = page.locator('.diff-line.ctx', { hasText: 'alpha' }).first()
    await expect(committedLine).toBeVisible()
    await page.locator('.segmented-btn[title="Blame lens — hover a line number for authorship"]').click()
    // Clicking a real code line's number opens the lens immediately (the hover path adds a 450ms delay on top).
    await committedLine.locator('.ln').last().click()
    await expect(page.locator('.blame-lens-tip')).toContainText('E2E User', { timeout: 20_000 })
})

test('graph search, squash range and context menu still work', async () => {
    await clearSelection()
    await page.locator('.commit-search-toggle').click()
    await page.locator('.commit-search input').fill('feat: add notes')
    await expect(page.locator('.graph-row')).toHaveCount(1)
    await page.locator('.commit-search input').fill('')
    await expect(page.locator('.graph-row')).toHaveCount(8)

    const rows = page.locator('.graph-row')
    await rows.nth(0).click()
    await rows.nth(1).click({ modifiers: ['Shift'] })
    await expect(page.locator('.solo-chip').filter({ hasText: 'Squash' })).toBeVisible()
    await page.keyboard.press('Escape')

    await rows.nth(0).click({ button: 'right' })
    await expect(page.locator('.commit-menu')).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(page.locator('.commit-menu')).toHaveCount(0)
})

test('commit search stays collapsed until opened, then keeps a live query on screen', async () => {
    await clearSelection()
    const toggle = page.locator('.commit-search-toggle')
    const field = page.locator('.commit-search')
    const input = field.locator('input')

    // Collapsed by default: the toolbar only carries the search icon.
    await expect(toggle).toBeVisible()
    await expect(field).toHaveCount(0)

    // The icon opens the field and hands it the caret.
    await toggle.click()
    await expect(field).toBeVisible()
    await expect(input).toBeFocused()

    // Esc on an empty field collapses it back to the icon.
    await page.keyboard.press('Escape')
    await expect(field).toHaveCount(0)
    await expect(toggle).toBeVisible()

    // Ctrl+F opens the collapsed field directly (the app shortcut twin).
    await page.keyboard.press('Control+f')
    await expect(field).toBeVisible()
    await expect(input).toBeFocused()

    // A live query keeps the field on screen when the keyboard leaves it.
    await input.fill('feat: add notes')
    await expect(page.locator('.graph-row')).toHaveCount(1)
    await page.keyboard.press('Escape')
    await expect(field).toBeVisible()
    await expect(input).not.toBeFocused()

    // × clears the query without collapsing the field, so the next search is one keystroke away.
    await page.locator('.search-clear').click()
    await expect(input).toHaveValue('')
    await expect(field).toBeVisible()
    await expect(input).toBeFocused()
    await expect(page.locator('.graph-row')).toHaveCount(8)

    // Once empty, leaving the field collapses it again.
    await page.locator('.graph-title').click()
    await expect(field).toHaveCount(0)
    await expect(toggle).toBeVisible()
})

test('commit submenu stays open while the pointer crosses the gap', async () => {
    await clearSelection()
    await page.locator('.graph-row').first().click({ button: 'right' })

    const trigger = page.locator('.commit-menu-item.has-sub')
    await trigger.hover()
    const submenu = page.locator('.commit-menu-sub')
    await expect(submenu).toBeVisible()

    const box = await trigger.boundingBox()
    if (!box) throw new Error('commit submenu trigger has no bounding box')
    const y = box.y + box.height / 2
    // The submenu starts 4px right of the item: this point is in the parent menu's
    // right padding, where a plain :hover chain drops and hides the submenu.
    await page.mouse.move(box.x + box.width - 1, y)
    await page.mouse.move(box.x + box.width + 2, y)
    await expect(submenu).toBeVisible()

    await page.mouse.move(box.x + box.width + 40, y)
    await expect(submenu).toBeVisible()

    await page.keyboard.press('Escape')
    await expect(page.locator('.commit-menu')).toHaveCount(0)
})

test('clicking large commits stays within a bounded memory envelope', async () => {
    await clearSelection()
    await page.locator('.repo-tab').first().click()
    await expect(page.locator('.graph-row').first()).toBeVisible()

    const bigRow = page.locator('.graph-row', { hasText: 'feat: big commit' }).first()
    const smallRow = page.locator('.graph-row', { hasText: 'chore: add image' }).first()
    const beforeMain = await mainProcessBytes(handle)
    const beforeRenderer = await page.evaluate(
        () => (performance as unknown as { memory?: { usedJSHeapSize: number } }).memory?.usedJSHeapSize ?? 0
    )

    // oxlint-disable no-await-in-loop -- sequential clicks are the scenario under test
    for (let i = 0; i < 3; i++) {
        await bigRow.click()
        await expect(page.locator('.file-row').first()).toBeVisible()
        await smallRow.click()
        await expect(page.locator('.file-row').first()).toBeVisible()
    }
    // oxlint-enable no-await-in-loop

    const afterMain = await mainProcessBytes(handle)
    const afterRenderer = await page.evaluate(
        () => (performance as unknown as { memory?: { usedJSHeapSize: number } }).memory?.usedJSHeapSize ?? 0
    )
    // oxlint-disable-next-line no-console -- the numbers are part of the test evidence
    console.log(
        `[memory] main heap ${(beforeMain / 1048576).toFixed(1)}MB → ${(afterMain / 1048576).toFixed(1)}MB; renderer JS heap ${(beforeRenderer / 1048576).toFixed(1)}MB → ${(afterRenderer / 1048576).toFixed(1)}MB`
    )
    expect(afterMain - beforeMain).toBeLessThan(200 * 1024 * 1024)
})

test('stage/unstage and hunk staging still work', async () => {
    await clearSelection()
    const initial = await page.evaluate(async () => {
        const api = (window as unknown as { api: any }).api
        return (await api.status()).files.find((f: any) => f.path === 'untracked-big.txt')
    })
    expect(initial?.unstaged).toBe('?')

    const row = page.locator('.file-row', { hasText: 'untracked-big.txt' }).first()
    await row.hover()
    await row.locator('button[title="Stage"]').click()
    await expect
        .poll(() =>
            page.evaluate(async () => {
                const api = (window as unknown as { api: any }).api
                return (await api.status()).files.find((f: any) => f.path === 'untracked-big.txt')?.staged
            })
        )
        .toBe('A')

    const stagedRow = page.locator('.file-row', { hasText: 'untracked-big.txt' }).first()
    await stagedRow.hover()
    await stagedRow.locator('button[title="Unstage"]').click()
    await expect
        .poll(() =>
            page.evaluate(async () => {
                const api = (window as unknown as { api: any }).api
                return (await api.status()).files.find((f: any) => f.path === 'untracked-big.txt')?.unstaged
            })
        )
        .toBe('?')

    // Hunk staging path (rawPatch → stageHunks) is untouched by the payload changes but must still work.
    await page.locator('.file-row', { hasText: 'mixed.txt' }).first().click()
    await expect(page.locator('.diff-view .diff-line').first()).toBeVisible()
    await page.locator('.diff-body .hunk-action').first().click()
    await expect(page.locator('.toast').filter({ hasText: 'staged' })).toBeVisible()
    await page.evaluate(() => (window as unknown as { api: any }).api.unstageAll())
})

test('AI context cap keeps a huge staged diff bounded', async () => {
    await clearSelection()
    const result = await page.evaluate(
        async ({ main }: { main: string }) => {
            const api = (window as unknown as { api: any }).api
            await api.ai.saveConfig({
                provider: 'opencode-go',
                opencodeGo: { token: 'e2e-fake-token', modelId: 'fake-model', models: [] },
                openrouter: { token: '', modelId: '', models: [] },
                commitInstructions: '',
            })
            await api.stageAll(main)
            const memory = (performance as unknown as { memory?: { usedJSHeapSize: number } }).memory
            const before = memory?.usedJSHeapSize ?? 0
            const started = Date.now()
            let error = ''
            try {
                await api.ai.generateCommitMessage('all', main)
            } catch (e) {
                error = String(e)
            }
            const elapsed = Date.now() - started
            const after = memory?.usedJSHeapSize ?? 0
            await api.unstageAll()
            return { error, elapsed, delta: after - before }
        },
        { main: fx.mainRepo }
    )
    // oxlint-disable-next-line no-console -- the numbers are part of the test evidence
    console.log(
        `[ai] elapsed=${result.elapsed}ms rendererDelta=${(result.delta / 1048576).toFixed(1)}MB error="${result.error.slice(0, 90)}"`
    )
    expect(result.error).not.toBe('')
    expect(result.elapsed).toBeLessThan(45_000)
    expect(result.delta).toBeLessThan(200 * 1024 * 1024)
})

test('overflowing repo tabs offer a searchable list of every open repo', async () => {
    const originalSize = await handle.app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.getSize())
    // Seven tabs no longer fit the strip at the minimum window width.
    await handle.app.evaluate(({ BrowserWindow }) => {
        BrowserWindow.getAllWindows()[0]?.setSize(1000, 760)
    })
    const trigger = page.getByRole('button', { name: 'All open repositories' })
    await expect(trigger).toBeVisible()
    await expect(trigger.locator('.tab-overflow-badge')).toHaveText('7')

    await trigger.click()
    const menu = page.locator('.repo-tabs-menu')
    const search = menu.getByRole('textbox', { name: 'Search open repositories' })
    await expect(search).toBeFocused()
    await expect(menu.locator('.repo-tabs-menu-item')).toHaveCount(7)

    await page.keyboard.type('extra-6')
    await expect(menu.locator('.repo-tabs-menu-item')).toHaveCount(1)
    await page.keyboard.press('Enter')
    await expect(menu).toHaveCount(0)
    await expect(page.locator('.repo-tab.active .repo-tab-name')).toHaveText('extra-6')

    // The picked tab is scrolled into the strip, not left behind its clipped edge.
    await expect
        .poll(() =>
            page.evaluate(() => {
                const strip = document.querySelector('.tab-scroll')!.getBoundingClientRect()
                const tab = document.querySelector('.repo-tab.active')!.getBoundingClientRect()
                return tab.left >= strip.left - 1 && tab.right <= strip.right + 1
            })
        )
        .toBe(true)

    // Escape closes the list without picking anything.
    await trigger.click()
    await expect(search).toBeFocused()
    await page.keyboard.press('Escape')
    await expect(menu).toHaveCount(0)
    await expect(page.locator('.repo-tab.active .repo-tab-name')).toHaveText('extra-6')

    await page.locator('.repo-tab', { hasText: 'main-repo' }).click()
    await expect(page.locator('.repo-tab.active .repo-tab-name')).toHaveText('main-repo')
    await handle.app.evaluate(({ BrowserWindow }, size) => {
        BrowserWindow.getAllWindows()[0]?.setSize(size[0]!, size[1]!)
    }, originalSize)
})
