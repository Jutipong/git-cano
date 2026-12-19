import { execFileSync } from 'node:child_process'

import { expect, test, type Locator, type Page } from '@playwright/test'

import { loadFixtures } from './fixtures'
import { launchApp, type AppHandle } from './launch'

const fx = loadFixtures()

// This suite pins Command Prompt and asserts PowerShell tab labels, both of which only exist on Windows.
test.skip(process.platform !== 'win32', 'terminal suite is Windows-only')
// Some tests spy on Electron's main process (webContents.send / shell.openExternal); the Tauri terminal is checked by hand for now
// (docs/tauri-windows-test.md) and by the PTY tests in src-tauri/src/terminal.rs.
test.skip(process.env.GITCANO_E2E_TARGET === 'tauri', 'terminal suite spies on the Electron main process')

test.describe.configure({ mode: 'serial' })

let handle: AppHandle
let page: Page

test.beforeAll(async () => {
    handle = await launchApp([fx.mainRepo, fx.opsRepo])
    page = handle.page
    await expect(page.locator('.repo-tab')).toHaveCount(2)
    // Pin the shell for this file: the shipped default is PowerShell 7, which may or may not exist on
    // the machine running the suite, and every test below asserts the resolved tab label.
    await page.keyboard.press('Control+,')
    await page.locator('.settings-nav-item', { hasText: 'Terminal' }).click()
    await page.locator('.settings-segmented .segmented-btn', { hasText: 'Command Prompt' }).click()
    await page.locator('.tools-modal .commit-close-btn').click()
    await expect(page.locator('.tools-modal')).toHaveCount(0)
})

test.afterAll(async () => {
    await handle?.app.close()
})

/** Types into the visible shell and waits for its echo to come back. */
async function runInTerminal(command: string, expectText: string): Promise<void> {
    await page.locator('.terminal-view:visible .xterm-helper-textarea').focus()
    await page.keyboard.type(command)
    await page.keyboard.press('Enter')
    await expect(page.locator('.terminal-view:visible .xterm-screen')).toContainText(expectText, { timeout: 30_000 })
}

test('graph toolbar button spawns one shell, then toggles the panel', async () => {
    await expect(page.locator('.terminal-panel')).toHaveCount(0)

    await page.locator('.graph-terminal-btn').click()
    await expect(page.locator('.terminal-panel')).toHaveCount(1)
    await expect(page.locator('.terminal-view .xterm')).toHaveCount(1)
    await expect(page.locator('.terminal-tab-label')).toHaveText('cmd 1')
    // Each repo tab badges its own live shells with the same terminal icon as the graph button;
    // the repo without a shell carries none.
    await expect(page.locator('.repo-tab').nth(0).locator('.terminal-count-badge')).toHaveText('1')
    await expect(page.locator('.repo-tab').nth(1).locator('.terminal-count-icon')).toHaveCount(0)
    // The header carries the repo's current branch in front of the font stepper.
    const branchChip = page.locator('.terminal-panel:visible .branch-chip')
    await expect(branchChip.locator('.branch-chip-name')).toHaveText('main')
    // Panel chrome speaks the app's UI font (like the repo tabs), not the terminal mono font, and the
    // chip keeps the full 30px pill (the graph header's compact copy is shorter).
    const uiFont = await page
        .locator('.repo-tab-name')
        .first()
        .evaluate(el => getComputedStyle(el).fontFamily)
    expect(
        await page
            .locator('.terminal-panel:visible .terminal-tab-label')
            .first()
            .evaluate(el => getComputedStyle(el).fontFamily)
    ).toBe(uiFont)
    expect(await branchChip.evaluate(el => getComputedStyle(el).fontFamily)).toBe(uiFont)
    expect(await branchChip.evaluate(el => el.getBoundingClientRect().height)).toBe(30)

    // Second press only hides — the shell keeps running (the panel stays mounted).
    await page.locator('.graph-terminal-btn').click()
    await expect(page.locator('.terminal-panel')).toBeHidden()
    // A hidden panel keeps its shell, so the repo tab badge stays.
    await expect(page.locator('.repo-tab').nth(0).locator('.terminal-count-badge')).toBeVisible()
    await page.locator('.graph-terminal-btn').click()
    await expect(page.locator('.terminal-panel')).toBeVisible()

    await runInTerminal('echo git-cano-terminal-ok', 'git-cano-terminal-ok')
})

test('the grid fills the panel width instead of leaving a scrollbar-sized dead band', async () => {
    // FitAddon's proposeDimensions kept DEFAULT_SCROLL_BAR_WIDTH (14px) out of the width it solved for even though
    // modern-ui.css hides the viewport scrollbar; sizing the grid from that alone left a dead band along the panel's
    // right edge (a TUI painting its own background shows it as a differently-coloured strip). The gap must stay
    // below one cell (8.4px at the default 14px terminal font) — 14-22px means the allowance leaked back in.
    if ((await page.locator('.terminal-panel:visible').count()) === 0) await page.locator('.graph-terminal-btn').click()
    await expect(page.locator('.terminal-view:visible .xterm-screen')).toHaveCount(1)

    const gap = await page.evaluate(() => {
        const panel = [...document.querySelectorAll<HTMLElement>('.terminal-panel')].find(el => el.offsetParent !== null)
        const host = panel?.querySelector<HTMLElement>('.terminal-host')
        const xterm = panel?.querySelector<HTMLElement>('.xterm')
        const screen = panel?.querySelector<HTMLElement>('.xterm-screen')
        if (!host || !xterm || !screen) return null
        const style = getComputedStyle(xterm)
        const padding = (parseFloat(style.paddingLeft) || 0) + (parseFloat(style.paddingRight) || 0)
        return host.clientWidth - padding - screen.offsetWidth
    })

    expect(gap).not.toBeNull()
    expect(gap as number).toBeGreaterThan(-2)
    expect(gap as number).toBeLessThan(12)
})

test('the second repo owns its own panel and keeps its shell while the first is on screen', async () => {
    await page.locator('.repo-tab').nth(1).click()
    await expect(page.locator('.repo-tab.active')).toHaveCount(1)
    // The first repo's shell is still alive while its tab is off screen.
    await expect(page.locator('.terminal-panel')).toHaveCount(1)

    await page.locator('.graph-terminal-btn').click()
    await expect(page.locator('.terminal-panel')).toHaveCount(2)
    // Both repo tabs now carry their own badge, one shell each.
    await expect(page.locator('.repo-tab .terminal-count-icon')).toHaveCount(2)

    // Each repo's panel renders only its own active shell.
    const labels = await page.locator('.terminal-panel:visible .terminal-tab-label').allTextContents()
    expect(labels).toEqual(['cmd 1'])

    // The graph toolbar badge counts only the active repo's shells — the background repo's shell stays
    // on that repo's own tab badge instead of inflating this number.
    const badge = page.locator('.graph-terminal-btn .terminal-count-badge')
    const terminalBtn = page.locator('.graph-terminal-btn')
    await expect(badge).toHaveText('1')
    await page.locator('.terminal-panel:visible .terminal-tab-add').click()
    await expect(badge).toHaveText('2')
    await expect(terminalBtn).toHaveAttribute('title', 'Hide terminal — 2 open')
    // The repo tab counts the same shells, and adding/reordering never leaks the other repo's one.
    await expect(page.locator('.repo-tab.active .terminal-count-badge')).toHaveText('2')
    await page.locator('.terminal-panel:visible .terminal-tab.active .terminal-tab-close').click()
    await page.locator('.confirm-dialog button', { hasText: 'Close terminal' }).click()
    await expect(badge).toHaveText('1')
    await expect(page.locator('.repo-tab.active .terminal-count-badge')).toHaveText('1')

    await page.locator('.repo-tab').nth(0).click()
    await expect(page.locator('.terminal-panel:visible .terminal-tab-label')).toHaveText('cmd 1')
    // The panel was on screen when the tab was clicked and the target panel is visible too, so the
    // returning repo's shell takes the keyboard without another click.
    await expect(page.locator('.terminal-view:visible .xterm-helper-textarea')).toBeFocused()
})

/**
 * Gaps (px) between the painted grid and the box the panel gives it, per axis, plus the painted cell
 * height. A grid that was solved from a box it no longer has shows up as a gap of one cell or more.
 */
function gridGaps(): Promise<{ x: number; y: number; cellY: number } | null> {
    return page.evaluate(() => {
        const panel = [...document.querySelectorAll<HTMLElement>('.terminal-panel')].find(el => el.offsetParent !== null)
        const host = panel?.querySelector<HTMLElement>('.terminal-host')
        const xterm = panel?.querySelector<HTMLElement>('.xterm')
        const screen = panel?.querySelector<HTMLElement>('.xterm-screen')
        const rows = panel?.querySelectorAll<HTMLElement>('.xterm-rows > div').length ?? 0
        if (!host || !xterm || !screen || rows === 0) return null
        const style = getComputedStyle(xterm)
        const padX = (parseFloat(style.paddingLeft) || 0) + (parseFloat(style.paddingRight) || 0)
        const padY = (parseFloat(style.paddingTop) || 0) + (parseFloat(style.paddingBottom) || 0)
        return {
            x: host.clientWidth - padX - screen.offsetWidth,
            y: host.clientHeight - padY - screen.offsetHeight,
            cellY: screen.offsetHeight / rows,
        }
    })
}

test('the grid re-fills the panel after a repo switch and after a hide/show', async () => {
    // A reveal stops painting the panel (display: none) and teleports it back into the graph column, so it comes back at the box
    // of the docked/expanded layout rather than the one it was fitted for. A single fit measured the teleported layout mid-frame
    // and the grid then stayed short of the panel until something else forced a resize — nudging the font size "cured" it. The
    // reveal now re-solves until the grid stops moving, so both axes stay within one untouched cell.
    const expectFullGrid = (when: string) =>
        expect
            .poll(
                async () => {
                    const gaps = await gridGaps()
                    if (!gaps) return 'no panel'
                    const full = gaps.x > -2 && gaps.x < 12 && gaps.y > -2 && gaps.y < gaps.cellY - 1
                    return full ? 'full' : `x=${gaps.x.toFixed(1)} y=${gaps.y.toFixed(1)} cell=${gaps.cellY.toFixed(1)}`
                },
                { message: when, timeout: 5000 }
            )
            .toBe('full')

    await expect(page.locator('.terminal-panel:visible')).toHaveCount(1)
    await expectFullGrid('before any switch')

    // Repo switch: the leaving panel hides, the returning one is teleported back into the docked strip.
    await page.locator('.repo-tab').nth(1).click()
    await expect(page.locator('.terminal-panel:visible .terminal-tab-label')).toHaveText('cmd 1')
    await expectFullGrid('after a repo switch')

    await page.locator('.repo-tab').nth(0).click()
    await expect(page.locator('.terminal-view:visible .xterm-helper-textarea')).toBeFocused()
    await expectFullGrid('after switching back')

    // Same repo, panel hidden and shown again — the box is unchanged, so only the reveal path can repair a stale grid.
    await page.keyboard.press('Control+`')
    await expect(page.locator('.terminal-panel:visible')).toHaveCount(0)
    await page.keyboard.press('Control+`')
    await expect(page.locator('.terminal-panel:visible')).toHaveCount(1)
    await expectFullGrid('after hiding and showing the panel')
})

test('the repo tab menu kills only that repo’s shells, and only while it owns one', async () => {
    const firstTab = page.locator('.repo-tab').nth(0)
    const secondTab = page.locator('.repo-tab').nth(1)
    const firstTabName = await firstTab.locator('.repo-tab-name').innerText()
    const kill = page.locator('.repo-tab-menu-action')
    // Both repos own one shell here; right-clicking the background tab must not switch to it.
    await secondTab.click({ button: 'right' })
    await expect(kill).toBeVisible()
    await expect(kill.locator('.terminal-count-badge')).toHaveText('1')
    await expect(page.locator('.repo-tab.active .repo-tab-name')).toHaveText(firstTabName)

    // Cancelling the shared confirm leaves both repos' shells running.
    await kill.click()
    await expect(page.locator('#confirm-dialog-title')).toContainText('Close terminal')
    await page.locator('.confirm-dialog button', { hasText: 'Cancel' }).click()
    await expect(page.locator('.confirm-dialog')).toHaveCount(0)
    await expect(page.locator('.terminal-panel')).toHaveCount(2)

    // The confirmed kill ends the ops repo's shell only: the main repo keeps its panel and badge.
    await secondTab.click({ button: 'right' })
    await kill.click()
    await page.locator('.confirm-dialog button', { hasText: 'Close terminal' }).click()
    await expect(page.locator('.terminal-panel')).toHaveCount(1)
    await expect(firstTab.locator('.terminal-count-badge')).toHaveText('1')
    await expect(secondTab.locator('.terminal-count-icon')).toHaveCount(0)
    // A repo with no shell gets no kill item at all.
    await secondTab.click({ button: 'right' })
    await expect(kill).toHaveCount(0)
    await page.keyboard.press('Escape')

    // Put the ops shell back so the serial tests below keep both repos with a shell.
    await secondTab.click()
    await page.locator('.graph-terminal-btn').click()
    await expect(page.locator('.terminal-panel')).toHaveCount(2)
    await firstTab.click()
    await expect(page.locator('.terminal-view:visible .xterm-helper-textarea')).toBeFocused()
})

test('full mode overlays the graph without moving the repo tab bar', async () => {
    const tabsBefore = await page.locator('.tab-bar').boundingBox()
    // Every repo keeps its own panel mounted, so always act on the one on screen.
    await page.locator('.terminal-panel:visible .icon-btn[title="Full height (Alt+Enter)"]').click()
    await expect(page.locator('.terminal-panel.terminal-overlay')).toHaveCount(1)
    // The teleport move must hand the keyboard back to the shell — both directions.
    await expect(page.locator('.terminal-view:visible .xterm-helper-textarea')).toBeFocused()
    const tabsAfter = await page.locator('.tab-bar').boundingBox()
    expect(tabsAfter?.y).toBe(tabsBefore?.y)
    expect(tabsAfter?.height).toBe(tabsBefore?.height)
    // The panel starts under the tab bar, not over it.
    const panel = await page.locator('.terminal-panel.terminal-overlay').boundingBox()
    expect(panel?.y).toBeGreaterThan(tabsAfter!.y + tabsAfter!.height - 1)

    await page.locator('.terminal-panel:visible .icon-btn[title="Exit full height (Alt+Enter)"]').click()
    await expect(page.locator('.terminal-panel.terminal-overlay')).toHaveCount(0)
    await expect(page.locator('.terminal-view:visible .xterm-helper-textarea')).toBeFocused()

    // Alt+Enter toggles the same state from the focused shell, and the keyboard stays in it.
    const shell = page.locator('.terminal-view:visible .xterm-helper-textarea')
    await shell.focus()
    await page.keyboard.press('Alt+Enter')
    await expect(page.locator('.terminal-panel.terminal-overlay')).toHaveCount(1)
    await expect(shell).toBeFocused()
    await page.keyboard.press('Alt+Enter')
    await expect(page.locator('.terminal-panel.terminal-overlay')).toHaveCount(0)
    await expect(shell).toBeFocused()

    // Scoped to the panel: with focus elsewhere the combo stays out of the app.
    await page.locator('.commit-search-toggle').focus()
    await page.keyboard.press('Alt+Enter')
    await expect(page.locator('.terminal-panel.terminal-overlay')).toHaveCount(0)
})

test('the full-width setting widens the full-height overlay over the Changes pane and the tab bar', async () => {
    const app = await page.locator('.app').boundingBox()
    const rightPane = await page.locator('.right-pane').boundingBox()
    const tabs = await page.locator('.tab-bar').boundingBox()

    // Off by default: the overlay stops 6px in front of the Changes pane (app padding + splitter gap)
    // and starts under the repo tab bar.
    await page.locator('.terminal-panel:visible .icon-btn[title="Full height (Alt+Enter)"]').click()
    await expect(page.locator('.terminal-panel.terminal-overlay')).toHaveCount(1)
    const contained = await page.locator('.terminal-panel.terminal-overlay').boundingBox()
    expect(contained!.x + contained!.width).toBeLessThanOrEqual(rightPane!.x + 1)
    expect(contained!.y).toBeGreaterThan(tabs!.y + tabs!.height - 1)

    // Flipping the setting re-lays the open overlay live: the right edge lands on `.app`'s 6px padding
    // and the top rises over the repo tab bar (`.terminal-overlay-window`).
    await page.keyboard.press('Control+,')
    await page.locator('.settings-nav-item', { hasText: 'Terminal' }).click()
    await page.locator('.tools-modal').getByRole('button', { name: 'Full window', exact: true }).click()
    expect(await page.evaluate(() => JSON.parse(localStorage.getItem('ui') ?? '{}').terminalFullWidth)).toBe(true)
    await page.locator('.tools-modal .commit-close-btn').click()
    const widened = await page.locator('.terminal-panel.terminal-overlay').boundingBox()
    expect(widened!.x + widened!.width).toBeGreaterThanOrEqual(app!.x + app!.width - 7)
    // The overlay now covers the tab bar instead of starting below it.
    expect(widened!.y).toBeLessThanOrEqual(tabs!.y + 1)

    // Restore the shipped default so the serial tests below start where the file expects them to.
    await page.keyboard.press('Control+,')
    await page.locator('.settings-nav-item', { hasText: 'Terminal' }).click()
    await page.locator('.tools-modal').getByRole('button', { name: 'Sidebar + Graph', exact: true }).click()
    expect(await page.evaluate(() => JSON.parse(localStorage.getItem('ui') ?? '{}').terminalFullWidth)).toBe(false)
    await page.locator('.tools-modal .commit-close-btn').click()
    // Dropping the setting puts the overlay back under the tab bar before it is closed.
    const restored = await page.locator('.terminal-panel.terminal-overlay').boundingBox()
    expect(restored!.y).toBeGreaterThan(tabs!.y + tabs!.height - 1)
    await page.locator('.terminal-panel:visible .icon-btn[title="Exit full height (Alt+Enter)"]').click()
    await expect(page.locator('.terminal-panel.terminal-overlay')).toHaveCount(0)
})

test('the docked strip floats over the Sidebar + Graph, and Full window widens it to three columns', async () => {
    const app = await page.locator('.app').boundingBox()
    const rightPane = await page.locator('.right-pane').boundingBox()

    // Docked, setting off (the shipped default): the strip floats over the bottom of the Sidebar +
    // Graph columns — the app's 6px frame on the left, and on the right the maximized overlay's own
    // edge, 6px in front of the Changes pane.
    const strip = page.locator('.terminal-panel.terminal-docked-wide')
    await expect(strip).toHaveCount(1)
    await expect(page.locator('.terminal-panel.terminal-docked-full')).toHaveCount(0)
    const docked = await strip.boundingBox()
    expect(docked!.x).toBeLessThanOrEqual(app!.x + 7)
    expect(docked!.x + docked!.width).toBeLessThanOrEqual(rightPane!.x + 1)
    expect(docked!.x + docked!.width).toBeGreaterThanOrEqual(rightPane!.x - 12)
    expect(docked!.y + docked!.height).toBeGreaterThanOrEqual(app!.y + app!.height - 7)
    // The drag handle follows the strip's width, and the float does not displace the graph.
    await expect(page.locator('.terminal-splitter-wide')).toHaveCount(1)
    await expect(page.locator('.terminal-splitter-full')).toHaveCount(0)
    await expect(page.locator('.graph-view')).toBeVisible()

    // Full window floats the same card across all three columns instead.
    await page.keyboard.press('Control+,')
    await page.locator('.settings-nav-item', { hasText: 'Terminal' }).click()
    await page.locator('.tools-modal').getByRole('button', { name: 'Full window', exact: true }).click()
    await page.locator('.tools-modal .commit-close-btn').click()
    const floating = page.locator('.terminal-panel.terminal-docked-full')
    await expect(floating).toHaveCount(1)
    await expect(page.locator('.terminal-panel.terminal-docked-wide')).toHaveCount(0)
    await expect(page.locator('.graph-view')).toBeVisible()
    const float = await floating.boundingBox()
    expect(float!.x).toBeLessThanOrEqual(app!.x + 7)
    expect(float!.x + float!.width).toBeGreaterThanOrEqual(app!.x + app!.width - 7)
    expect(float!.y + float!.height).toBeGreaterThanOrEqual(app!.y + app!.height - 7)
    // The full-width drag handle rides the floating panel's top edge.
    await expect(page.locator('.terminal-splitter-full')).toHaveCount(1)
    await expect(page.locator('.terminal-splitter-wide')).toHaveCount(0)

    // Restore the shipped default so the serial tests below start where the file expects them to.
    await page.keyboard.press('Control+,')
    await page.locator('.settings-nav-item', { hasText: 'Terminal' }).click()
    await page.locator('.tools-modal').getByRole('button', { name: 'Sidebar + Graph', exact: true }).click()
    await page.locator('.tools-modal .commit-close-btn').click()
    await expect(page.locator('.terminal-panel.terminal-docked-full')).toHaveCount(0)
    await expect(page.locator('.terminal-panel.terminal-docked-wide')).toHaveCount(1)
    await expect(page.locator('.terminal-splitter-full')).toHaveCount(0)
    await expect(page.locator('.terminal-splitter-wide')).toHaveCount(1)
})

test('full mode survives a hide from every reachable gesture; only the minimize button leaves it', async () => {
    const panel = page.locator('.terminal-panel:visible')
    const fullBtn = panel.locator('.icon-btn[title="Full height (Alt+Enter)"]')
    const overlay = page.locator('.terminal-panel.terminal-overlay')

    // Ctrl+` hides the overlay and brings it back untouched, keyboard included.
    await fullBtn.click()
    await expect(overlay).toHaveCount(1)
    await page.keyboard.press('Control+`')
    await expect(page.locator('.terminal-panel:visible')).toHaveCount(0)
    await page.keyboard.press('Control+`')
    await expect(panel).toBeVisible()
    await expect(overlay).toHaveCount(1)
    await expect(page.locator('.terminal-view:visible .xterm-helper-textarea')).toBeFocused()

    // The header hide button hides, it does not resize: the next show lands straight back in the overlay.
    await panel.locator('.icon-btn[title*="Hide panel"]').click()
    await expect(page.locator('.terminal-panel:visible')).toHaveCount(0)
    await page.keyboard.press('Control+`')
    await expect(panel).toBeVisible()
    await expect(overlay).toHaveCount(1)
    await expect(page.locator('.terminal-view:visible .xterm-helper-textarea')).toBeFocused()

    // The palette toggle behaves the same: hide, then show straight back into the overlay.
    const paletteTerminal = page.locator('.palette-item').filter({ has: page.locator('.palette-label', { hasText: /^Terminal$/ }) })
    await page.keyboard.press('Control+p')
    await paletteTerminal.click()
    await expect(page.locator('.terminal-panel:visible')).toHaveCount(0)
    await page.keyboard.press('Control+p')
    await paletteTerminal.click()
    await expect(panel).toBeVisible()
    await expect(overlay).toHaveCount(1)
    await expect(page.locator('.terminal-view:visible .xterm-helper-textarea')).toBeFocused()

    // The graph toolbar button has no full-mode case to cover: the overlay hides GraphView (`v-show`), so the
    // button is unreachable while the panel is expanded. The minimize button is the only way back to the strip.
    await panel.locator('.icon-btn[title="Exit full height (Alt+Enter)"]').click()
    await expect(overlay).toHaveCount(0)
    await expect(panel).toBeVisible()
})

test('font size buttons change the terminal scale only', async () => {
    const readUi = () => page.evaluate(() => JSON.parse(localStorage.getItem('ui') ?? '{}'))
    const before = await readUi()
    const rowsBefore = await page.locator('.terminal-view:visible .xterm-rows').getAttribute('style')

    await page.locator('.terminal-panel:visible .terminal-font-btn', { hasText: 'A+' }).click()

    // The terminal's own size is a separate persisted setting, and the UI scale must not move.
    const after = await readUi()
    expect(after.terminalFontSize).toBeGreaterThan(before.terminalFontSize)
    expect(after.fontSize).toBe(before.fontSize)
    await expect(page.locator('.terminal-view:visible .xterm-rows')).not.toHaveAttribute('style', rowsBefore ?? '')
})

test('terminal tabs rename on double-click and keep their number through a reorder', async () => {
    const panel = page.locator('.terminal-panel:visible')
    await panel.locator('.terminal-tab-add').click()
    await expect(panel.locator('.terminal-tab')).toHaveCount(2)
    await expect(panel.locator('.terminal-tab-label')).toHaveText(['cmd 1', 'cmd 2'])

    // The number belongs to the tab, not the slot: dragging the second shell in front keeps its name.
    await panel
        .locator('.terminal-tab')
        .nth(1)
        .dragTo(panel.locator('.terminal-tab').first(), {
            targetPosition: { x: 2, y: 8 },
        })
    await expect(panel.locator('.terminal-tab-label')).toHaveText(['cmd 2', 'cmd 1'])
    await panel
        .locator('.terminal-tab')
        .nth(1)
        .dragTo(panel.locator('.terminal-tab').first(), {
            targetPosition: { x: 2, y: 8 },
        })
    await expect(panel.locator('.terminal-tab-label')).toHaveText(['cmd 1', 'cmd 2'])

    // Rename each so the later drag is unambiguous even if the derived labels ever collide.
    const rename = async (index: number, name: string) => {
        await panel.locator('.terminal-tab-label').nth(index).dblclick()
        // `.fill()` focuses the field itself — assert the app put the caret there, or a broken
        // focus call (a v-for ref collected as an array) would slip through.
        await expect(panel.locator('.terminal-tab-rename')).toBeFocused()
        await panel.locator('.terminal-tab-rename').fill(name)
        await page.keyboard.press('Enter')
    }
    await rename(0, 'build')
    await rename(1, 'serve')
    await expect(panel.locator('.terminal-tab-label')).toHaveText(['build', 'serve'])

    // Drag the second tab in front of the first (same interaction as the repo tabs).
    await panel
        .locator('.terminal-tab')
        .nth(1)
        .dragTo(panel.locator('.terminal-tab').first(), {
            targetPosition: { x: 2, y: 8 },
        })
    await expect(panel.locator('.terminal-tab-label')).toHaveText(['serve', 'build'])
    // The drag started on a pill, which took the keyboard away from the shell; a reorder keeps `activeId`, so the
    // drop has to hand it back (previously the panel stayed "unfocused" after this gesture).
    await expect(panel.locator('.terminal-view:visible .xterm-helper-textarea')).toBeFocused()

    // Reordering moved the labels, not the shells: the tab on screen is still a live shell.
    await runInTerminal('echo after-reorder-ok', 'after-reorder-ok')
})

test('terminal tabs move with the arrow keys without leaving the strip', async () => {
    const panel = page.locator('.terminal-panel:visible')
    const active = panel.locator('.terminal-tab.active')
    await expect(panel.locator('.terminal-tab')).toHaveCount(2)
    await active.focus()
    const before = await active.locator('.terminal-tab-label').textContent()

    await page.keyboard.press('ArrowRight')
    await expect(panel.locator('.terminal-tab.active')).toBeFocused()
    expect(await panel.locator('.terminal-tab.active .terminal-tab-label').textContent()).not.toBe(before)

    await page.keyboard.press('ArrowLeft')
    await expect(panel.locator('.terminal-tab.active .terminal-tab-label')).toHaveText(before ?? '')
})

test('the whole tab pill is clickable, so switching needs no aim at the label', async () => {
    const panel = page.locator('.terminal-panel:visible')
    const tabs = panel.locator('.terminal-tab')
    await expect(tabs).toHaveCount(2)

    // A short label ("cmd 1") still gets a comfortable 120px pill — read from the computed style so the
    // window's zoom cannot skew the number.
    expect(await tabs.first().evaluate(el => getComputedStyle(el).minWidth)).toBe('120px')

    // Park the active shell on the first tab through its label — the one target that always worked.
    await tabs.first().locator('.terminal-tab-label').click()
    await expect(tabs.first()).toHaveClass(/active/)

    // The pill's own band above the label, and the gap the ✕ leaves in front of it, used to be inert:
    // nothing there was the label. Both must switch shells like any other part of the tab.
    await tabs.nth(1).click({ position: { x: 12, y: 3 } })
    await expect(tabs.nth(1)).toHaveClass(/active/)
    await tabs.first().click({ position: { x: 75, y: 16 } })
    await expect(tabs.first()).toHaveClass(/active/)

    // The ✕ stays out of the hit test while it is invisible — a press on the tab's right side must not
    // kill the shell — and becomes clickable the moment the pill is hovered.
    const closeBtn = tabs.nth(1).locator('.terminal-tab-close')
    expect(await closeBtn.evaluate(el => getComputedStyle(el).pointerEvents)).toBe('none')
    await tabs.nth(1).hover()
    expect(await closeBtn.evaluate(el => getComputedStyle(el).pointerEvents)).toBe('auto')

    // Double-clicking the pill itself renames too (the handler used to live on the label alone).
    await tabs.first().dblclick({ position: { x: 12, y: 3 } })
    await expect(panel.locator('.terminal-tab-rename')).toBeFocused()
    await page.keyboard.press('Escape')
    await expect(panel.locator('.terminal-tab-rename')).toHaveCount(0)
})

test('Alt+R in the focused terminal renames the active tab and hands the keyboard back', async () => {
    const panel = page.locator('.terminal-panel:visible')
    const shell = page.locator('.terminal-view:visible .xterm-helper-textarea')
    const activeLabel = panel.locator('.terminal-tab.active .terminal-tab-label')
    const renameInput = panel.locator('.terminal-tab-rename')
    const before = (await activeLabel.textContent())?.trim() ?? ''

    // Esc cancels: the label stays and the shell takes the keyboard back.
    await shell.focus()
    await page.keyboard.press('Alt+R')
    await expect(renameInput).toBeFocused()
    await expect(renameInput).toHaveValue(before)
    await page.keyboard.press('Escape')
    await expect(renameInput).toHaveCount(0)
    await expect(activeLabel).toHaveText(before)
    await expect(shell).toBeFocused()

    // Enter commits the new name, again back in the shell.
    await page.keyboard.press('Alt+R')
    await expect(renameInput).toBeFocused()
    await renameInput.fill('alt-r')
    await page.keyboard.press('Enter')
    await expect(renameInput).toHaveCount(0)
    await expect(activeLabel).toHaveText('alt-r')
    await expect(shell).toBeFocused()

    // Restore the name so later tests see the labels they expect.
    await page.keyboard.press('Alt+R')
    await renameInput.fill(before)
    await page.keyboard.press('Enter')
    await expect(activeLabel).toHaveText(before)

    // Scoped to the panel: with focus elsewhere the combo stays out of the app.
    await page.locator('.commit-search-toggle').focus()
    await page.keyboard.press('Alt+R')
    await expect(renameInput).toHaveCount(0)
})

test('tab drops on pane edges form ordered groups, and drags of groups or the visible tab are blocked', async () => {
    const panel = page.locator('.terminal-panel:visible')
    const tabs = panel.locator('.terminal-tab')
    const panes = panel.locator('.terminal-pane:visible')
    const views = panel.locator('.terminal-views')
    await expect(tabs).toHaveCount(2)
    const [first, second] = (await panel.locator('.terminal-tab-label').allTextContents()).map(label => label.trim()) as [
        string,
        string,
    ]
    await tabs.first().click()
    await expect(panes).toHaveCount(1)

    // A tab drag shows the result ghost (NEW) on the half the shell will occupy.
    await page.evaluate(() => {
        const panel = [...document.querySelectorAll<HTMLElement>('.terminal-panel')].find(el => el.offsetParent !== null)!
        const tab = panel.querySelectorAll<HTMLElement>('.terminal-tab')[1]!
        tab.dispatchEvent(new DragEvent('dragstart', { bubbles: true, cancelable: true, dataTransfer: new DataTransfer() }))
        const views = panel.querySelector<HTMLElement>('.terminal-views')!
        const box = views.getBoundingClientRect()
        views.dispatchEvent(
            new DragEvent('dragover', {
                bubbles: true,
                cancelable: true,
                clientX: box.left + box.width * 0.85,
                clientY: box.top + box.height / 2,
                dataTransfer: new DataTransfer(),
            })
        )
    })
    await expect(panel.locator('.terminal-drop-ghost.col')).toHaveCount(1)
    await expect(panel.locator('.terminal-drop-ghost-new .terminal-pane-label')).toHaveText(second)
    await expect(panel.locator('.terminal-drop-ghost-tag')).toHaveText('NEW')
    await page.evaluate(() => {
        const panel = [...document.querySelectorAll<HTMLElement>('.terminal-panel')].find(el => el.offsetParent !== null)!
        panel.querySelectorAll<HTMLElement>('.terminal-tab')[1]!.dispatchEvent(
            new DragEvent('dragend', { bubbles: true, dataTransfer: new DataTransfer() })
        )
    })
    await expect(panel.locator('.terminal-drop-ghost')).toHaveCount(0)

    // Dropping the second shell on the right edge of the first makes one group tab with two panes.
    const viewsBox = (await views.boundingBox())!
    await tabs.nth(1).dragTo(views, { targetPosition: { x: viewsBox.width * 0.85, y: viewsBox.height / 2 } })
    await expect(tabs).toHaveCount(1)
    await expect(panel.locator('.terminal-tab-label')).toHaveText('Group 1')
    await expect(tabs.first().locator('.terminal-tab-split')).toHaveCount(1)
    await expect(panes).toHaveCount(2)
    const paneOf = (name: string) =>
        panel.locator('.terminal-pane', { has: page.locator('.terminal-pane-label', { hasText: name }) })
    const xOf = async (name: string) => (await paneOf(name).boundingBox())?.x ?? -1
    expect(await xOf(first)).toBeLessThan(await xOf(second))
    await expect(panel.locator('.terminal-pane.active-pane .terminal-pane-label')).toHaveText(second)
    await expect(panel.locator('.terminal-pane.active-pane .xterm-helper-textarea')).toBeFocused()

    // A new shell is always its own single tab, never auto-joined to the active group.
    await panel.locator('.terminal-tab-add').click()
    await expect(tabs).toHaveCount(2)
    const third = ((await tabs.nth(1).locator('.terminal-tab-label').textContent()) ?? '').trim()
    await expect(tabs.nth(1).locator('.terminal-tab-split')).toHaveCount(0)
    await expect(panes).toHaveCount(1)
    await expect(panel.locator('.terminal-pane-bar:visible')).toHaveCount(0)

    // The tab that is currently on screen cannot be dropped on a pane edge: dashed frame + pill, no ghost.
    await page.evaluate(() => {
        const panel = [...document.querySelectorAll<HTMLElement>('.terminal-panel')].find(el => el.offsetParent !== null)!
        const tab = panel.querySelectorAll<HTMLElement>('.terminal-tab')[1]!
        tab.dispatchEvent(new DragEvent('dragstart', { bubbles: true, cancelable: true, dataTransfer: new DataTransfer() }))
        const views = panel.querySelector<HTMLElement>('.terminal-views')!
        const box = views.getBoundingClientRect()
        views.dispatchEvent(
            new DragEvent('dragover', {
                bubbles: true,
                cancelable: true,
                clientX: box.left + box.width * 0.85,
                clientY: box.top + box.height / 2,
                dataTransfer: new DataTransfer(),
            })
        )
    })
    await expect(panel.locator('.terminal-drop-blocked-frame')).toHaveCount(1)
    await expect(panel.locator('.terminal-drop-blocked-pill')).toHaveCount(1)
    await expect(panel.locator('.terminal-drop-ghost')).toHaveCount(0)
    await page.evaluate(() => {
        const panel = [...document.querySelectorAll<HTMLElement>('.terminal-panel')].find(el => el.offsetParent !== null)!
        panel.querySelectorAll<HTMLElement>('.terminal-tab')[1]!.dispatchEvent(
            new DragEvent('dragend', { bubbles: true, dataTransfer: new DataTransfer() })
        )
    })
    await expect(panel.locator('.terminal-drop-blocked-frame')).toHaveCount(0)

    // Re-activate the group, then drop the new shell on the left edge of the first pane.
    await tabs.first().click()
    await expect(panes).toHaveCount(2)
    const firstBox = (await paneOf(first).boundingBox())!
    await tabs.nth(1).dragTo(paneOf(first), { targetPosition: { x: firstBox.width * 0.15, y: firstBox.height / 2 } })
    await expect(tabs).toHaveCount(1)
    await expect(panes).toHaveCount(3)
    await expect(panel.locator('.terminal-pane.active-pane .terminal-pane-label')).toHaveText(third)
    await expect(panel.locator('.terminal-pane.active-pane .xterm-helper-textarea')).toBeFocused()
    const ordered = await (panel.locator('.terminal-pane:visible .terminal-pane-label').evaluateAll(els =>
        els.map(el => ({ text: (el.textContent ?? '').trim(), x: el.getBoundingClientRect().x }))
    ))
    expect(ordered.sort((a, b) => a.x - b.x).map(item => item.text)).toEqual([third, first, second])

    // Dragging the group pill onto a pane edge is blocked too (groups never merge through a drop).
    await page.evaluate(() => {
        const panel = [...document.querySelectorAll<HTMLElement>('.terminal-panel')].find(el => el.offsetParent !== null)!
        const tab = panel.querySelector<HTMLElement>('.terminal-tab')!
        tab.dispatchEvent(new DragEvent('dragstart', { bubbles: true, cancelable: true, dataTransfer: new DataTransfer() }))
        const views = panel.querySelector<HTMLElement>('.terminal-views')!
        const box = views.getBoundingClientRect()
        views.dispatchEvent(
            new DragEvent('dragover', {
                bubbles: true,
                cancelable: true,
                clientX: box.left + box.width * 0.85,
                clientY: box.top + box.height / 2,
                dataTransfer: new DataTransfer(),
            })
        )
    })
    await expect(panel.locator('.terminal-drop-blocked-frame')).toHaveCount(1)
    await expect(panel.locator('.terminal-drop-blocked-pill')).toContainText('Groups')
    await expect(panel.locator('.terminal-drop-ghost')).toHaveCount(0)
    await page.evaluate(() => {
        const panel = [...document.querySelectorAll<HTMLElement>('.terminal-panel')].find(el => el.offsetParent !== null)!
        panel.querySelector<HTMLElement>('.terminal-tab')!.dispatchEvent(
            new DragEvent('dragend', { bubbles: true, dataTransfer: new DataTransfer() })
        )
    })
    await expect(panel.locator('.terminal-drop-blocked-frame')).toHaveCount(0)
})

test('group and pane renames are separate: Alt+R, double-click chip, Shift+Alt+R', async () => {
    const panel = page.locator('.terminal-panel:visible')
    const tabs = panel.locator('.terminal-tab')
    const paneOf = (name: string) =>
        panel.locator('.terminal-pane', { has: page.locator('.terminal-pane-label', { hasText: name }) })
    const shell = panel.locator('.terminal-pane.active-pane .xterm-helper-textarea')
    await expect(shell).toBeFocused()

    // Alt+R renames the group pill.
    await page.keyboard.press('Alt+R')
    const entryRename = panel.locator('.terminal-tab-rename')
    await expect(entryRename).toBeFocused()
    await expect(entryRename).toHaveValue('Group 1')
    await entryRename.fill('ship')
    await page.keyboard.press('Enter')
    await expect(panel.locator('.terminal-tab-label')).toHaveText('ship')
    await expect(shell).toBeFocused()

    // Double-clicking a pane chip renames only that terminal inside the group. Read the chips in visual order —
    // the DOM order is the flat shell creation order, not the group layout order.
    const visualChips = await panel.locator('.terminal-pane:visible .terminal-pane-label').evaluateAll(els =>
        els
            .map(el => ({ text: (el.textContent ?? '').trim(), x: el.getBoundingClientRect().x }))
            .sort((a, b) => a.x - b.x)
            .map(item => item.text)
    )
    const [activeName, leftChip, rightChip] = visualChips as [string, string, string]
    await paneOf(leftChip).locator('.terminal-pane-label').dblclick()
    const paneRename = panel.locator('.terminal-pane-rename')
    await expect(paneRename).toBeFocused()
    await expect(paneRename).toHaveValue(leftChip)
    await paneRename.fill('left')
    await page.keyboard.press('Enter')
    await expect(paneOf('left').locator('.terminal-pane-label')).toHaveText('left')
    await expect(shell).toBeFocused()

    await paneOf(rightChip).locator('.terminal-pane-label').dblclick()
    await expect(paneRename).toBeFocused()
    await paneRename.fill('right')
    await page.keyboard.press('Enter')
    await expect(paneOf('right').locator('.terminal-pane-label')).toHaveText('right')
    await expect(shell).toBeFocused()

    // Shift+Alt+R renames the active pane's terminal; Esc cancels and hands the keyboard back.
    await page.keyboard.press('Shift+Alt+R')
    await expect(paneRename).toBeFocused()
    await expect(paneRename).toHaveValue(activeName)
    await page.keyboard.press('Escape')
    await expect(paneRename).toHaveCount(0)
    await expect(paneOf(activeName).locator('.terminal-pane-label')).toHaveText(activeName)
    await expect(shell).toBeFocused()

    await page.keyboard.press('Shift+Alt+R')
    await expect(paneRename).toBeFocused()
    await paneRename.fill('center')
    await page.keyboard.press('Enter')
    await expect(paneOf('center').locator('.terminal-pane-label')).toHaveText('center')
    await expect(shell).toBeFocused()

    // With a single active entry, Shift+Alt+R renames that tab just like Alt+R.
    await panel.locator('.terminal-tab-add').click()
    await expect(tabs).toHaveCount(2)
    await expect(panel.locator('.terminal-view:visible .xterm-helper-textarea')).toBeFocused()
    await page.keyboard.press('Shift+Alt+R')
    await expect(entryRename).toBeFocused()
    await entryRename.fill('solo')
    await page.keyboard.press('Enter')
    await expect(tabs.nth(1).locator('.terminal-tab-label')).toHaveText('solo')
    await expect(panel.locator('.terminal-view:visible .xterm-helper-textarea')).toBeFocused()
})

test('Remove from split detaches named tabs and collapses a group; context menus cover dissolve, rename and close', async () => {
    const panel = page.locator('.terminal-panel:visible')
    const tabs = panel.locator('.terminal-tab')
    const panes = panel.locator('.terminal-pane:visible')
    const views = panel.locator('.terminal-views')
    const paneOf = (name: string) =>
        panel.locator('.terminal-pane', { has: page.locator('.terminal-pane-label', { hasText: name }) })
    const tabOf = (name: string) =>
        panel.locator('.terminal-tab', { has: page.locator('.terminal-tab-label', { hasText: name }) })
    const activeShell = panel.locator('.terminal-pane.active-pane .xterm-helper-textarea')
    const menu = page.locator('.terminal-tab-menu')

    await expect(tabs).toHaveCount(2)
    await tabOf('ship').click()
    await expect(panes).toHaveCount(3)

    // The pane bar's Remove from split takes the right pane out as a plain tab right after the group.
    await paneOf('right').hover()
    await paneOf('right').locator('.terminal-pane-unsplit').click()
    await expect(panes).toHaveCount(2)
    await expect(panel.locator('.terminal-tab-label')).toHaveText(['ship', 'right', 'solo'])
    await expect(tabs.first().locator('.terminal-tab-split')).toHaveCount(1)
    await expect(activeShell).toBeFocused()
    await expect(panel.locator('.terminal-pane.active-pane .terminal-pane-label')).toHaveText('center')

    // A pane chip's context menu offers rename, detach, dissolve and close without switching the active pane.
    await paneOf('left').locator('.terminal-pane-label').click({ button: 'right' })
    await expect(menu).toBeVisible()
    await expect(menu.locator('.ctx-text')).toHaveText([
        'Rename terminal',
        'Remove from split',
        'Remove from split all',
        'Close terminal',
    ])
    await expect(panel.locator('.terminal-pane.active-pane .terminal-pane-label')).toHaveText('center')
    await menu.locator('.ctx-item', { hasText: 'Remove from split' }).first().click()
    await expect(menu).toHaveCount(0)
    // The group is down to one member, so it collapses to the remaining shell's own tab and drops the group name.
    await expect(tabs).toHaveCount(4)
    await expect(panel.locator('.terminal-tab-label')).toHaveText(['center', 'left', 'right', 'solo'])
    await expect(panel.locator('.terminal-tab-split')).toHaveCount(0)
    await expect(panes).toHaveCount(1)
    await expect(activeShell).toBeFocused()

    // Build a fresh 3-pane group in reading order: center | left / right, with solo staying outside.
    await tabOf('center').click()
    const viewsBox = (await views.boundingBox())!
    await tabs.nth(1).dragTo(views, { targetPosition: { x: viewsBox.width * 0.85, y: viewsBox.height / 2 } })
    await expect(panes).toHaveCount(2)
    await expect(tabs).toHaveCount(3)
    const groupTab = panel.locator('.terminal-tab', { has: page.locator('.terminal-tab-split') })
    await expect(groupTab).toHaveCount(1)
    const leftBox = (await paneOf('left').boundingBox())!
    await tabs.nth(1).dragTo(paneOf('left'), { targetPosition: { x: leftBox.width * 0.85, y: leftBox.height / 2 } })
    await expect(panes).toHaveCount(3)
    await expect(tabs).toHaveCount(2)
    const chipOrder = await panel.locator('.terminal-pane:visible .terminal-pane-label').evaluateAll(els =>
        els.map(el => ({ text: (el.textContent ?? '').trim(), x: el.getBoundingClientRect().x }))
    )
    expect(chipOrder.sort((a, b) => a.x - b.x).map(item => item.text)).toEqual(['center', 'left', 'right'])
    await expect(panel.locator('.terminal-pane.active-pane .terminal-pane-label')).toHaveText('right')
    await expect(activeShell).toBeFocused()

    // Right-clicking the group pill from the menu: Remove from split all dissolves it in layout order.
    await groupTab.click({ button: 'right' })
    await expect(menu).toBeVisible()
    await expect(menu.locator('.ctx-text')).toHaveText(['Rename', 'Remove from split all', 'Close group'])
    await menu.locator('.ctx-item', { hasText: 'Remove from split all' }).click()
    await expect(menu).toHaveCount(0)
    await expect(tabs).toHaveCount(4)
    await expect(panel.locator('.terminal-tab-label')).toHaveText(['center', 'left', 'right', 'solo'])
    await expect(panel.locator('.terminal-tab-split')).toHaveCount(0)
    // The member that was active in the group becomes the active single entry.
    await expect(tabOf('right')).toHaveClass(/active/)
    await expect(panes).toHaveCount(1)
    await expect(activeShell).toBeFocused()

    // Single pill menu: Rename focuses the pill input, Esc returns to the active shell.
    await tabOf('solo').click({ button: 'right' })
    await expect(menu).toBeVisible()
    await expect(menu.locator('.ctx-text')).toHaveText(['Rename', 'Close terminal'])
    await expect(tabOf('right')).toHaveClass(/active/)
    await menu.locator('.ctx-item', { hasText: 'Rename' }).click()
    const entryRename = panel.locator('.terminal-tab-rename')
    await expect(entryRename).toBeFocused()
    await expect(entryRename).toHaveValue('solo')
    await page.keyboard.press('Escape')
    await expect(entryRename).toHaveCount(0)
    await expect(activeShell).toBeFocused()

    // Closing a non-active single through the menu keeps the active entry and hands the keyboard back.
    await tabOf('solo').click({ button: 'right' })
    await menu.locator('.ctx-item', { hasText: 'Close terminal' }).click()
    await expect(page.locator('#confirm-dialog-title')).toContainText('Close solo')
    await page.locator('.confirm-dialog button', { hasText: 'Cancel' }).click()
    await expect(panel.locator('.terminal-tab-label')).toHaveText(['center', 'left', 'right', 'solo'])
    await expect(activeShell).toBeFocused()
    await tabOf('solo').click({ button: 'right' })
    await menu.locator('.ctx-item', { hasText: 'Close terminal' }).click()
    await page.locator('.confirm-dialog button', { hasText: 'Close terminal' }).click()
    await expect(panel.locator('.terminal-tab-label')).toHaveText(['center', 'left', 'right'])
    await expect(tabOf('right')).toHaveClass(/active/)
    await expect(activeShell).toBeFocused()
})

test('closing a group confirms, kills its members only, and keyboard entry/pane navigation follows the group model', async () => {
    const panel = page.locator('.terminal-panel:visible')
    const tabs = panel.locator('.terminal-tab')
    const panes = panel.locator('.terminal-pane:visible')
    const views = panel.locator('.terminal-views')
    const tabOf = (name: string) =>
        panel.locator('.terminal-tab', { has: page.locator('.terminal-tab-label', { hasText: name }) })
    const activeShell = panel.locator('.terminal-pane.active-pane .xterm-helper-textarea')
    const activeChip = panel.locator('.terminal-pane.active-pane .terminal-pane-label')

    // Put center and left into a group, leaving right as a single tab.
    await tabOf('center').click()
    const viewsBox = (await views.boundingBox())!
    await tabOf('left').dragTo(views, { targetPosition: { x: viewsBox.width * 0.85, y: viewsBox.height / 2 } })
    await expect(panes).toHaveCount(2)
    await expect(tabs).toHaveCount(2)
    const groupTab = panel.locator('.terminal-tab', { has: page.locator('.terminal-tab-split') })
    await expect(groupTab).toHaveCount(1)
    await expect(page.locator('.repo-tab.active .terminal-count-badge')).toHaveText('3')

    // ✕ on the group pill confirms with the group name + member rows; Cancel kills nothing.
    await groupTab.locator('.terminal-tab-close').click()
    await expect(page.locator('#confirm-dialog-title')).toContainText('Close Group 1')
    const rows = page.locator('.confirm-dialog .confirm-target-rows')
    await expect(rows).toContainText('center')
    await expect(rows).toContainText('left')
    await page.locator('.confirm-dialog button', { hasText: 'Cancel' }).click()
    await expect(tabs).toHaveCount(2)
    await expect(page.locator('.repo-tab.active .terminal-count-badge')).toHaveText('3')
    await expect(activeShell).toBeFocused()

    await groupTab.locator('.terminal-tab-close').click()
    await page.locator('.confirm-dialog button', { hasText: 'Close group' }).click()
    await expect(tabs).toHaveCount(1)
    await expect(panel.locator('.terminal-tab-label')).toHaveText('right')
    await expect(panel.locator('.terminal-tab-split')).toHaveCount(0)
    await expect(page.locator('.repo-tab.active .terminal-count-badge')).toHaveText('1')
    // The other repo's panel and shell are untouched.
    await expect(page.locator('.terminal-panel')).toHaveCount(2)
    await expect(page.locator('.repo-tab').nth(1).locator('.terminal-count-badge')).toHaveText('1')
    await expect(panel.locator('.terminal-view:visible .xterm-helper-textarea')).toBeFocused()

    // Fresh shells: standalone entry plus a two-pane group.
    await page.keyboard.press('Control+t')
    await expect(tabs).toHaveCount(2)
    await page.keyboard.press('Control+t')
    await expect(tabs).toHaveCount(3)
    const [first, second, third] = (await panel.locator('.terminal-tab-label').allTextContents()).map(label => label.trim()) as [
        string,
        string,
        string,
    ]
    expect(first).toBe('right')
    await tabs.first().click()
    const secondViewsBox = (await views.boundingBox())!
    await tabs.nth(1).dragTo(views, { targetPosition: { x: secondViewsBox.width * 0.85, y: secondViewsBox.height / 2 } })
    await expect(panes).toHaveCount(2)
    await expect(tabs).toHaveCount(2)
    await expect(activeChip).toHaveText(second)
    await expect(activeShell).toBeFocused()

    // Ctrl+T always adds a single entry, never silently joins the active group.
    await page.keyboard.press('Control+t')
    await expect(tabs).toHaveCount(3)
    await expect(panes).toHaveCount(1)
    await expect(panel.locator('.terminal-pane-bar:visible')).toHaveCount(0)
    const extra = ((await tabs.nth(2).locator('.terminal-tab-label').textContent()) ?? '').trim()

    // Ctrl+W closes that standalone shell through the normal confirm.
    await page.keyboard.press('Control+w')
    await expect(page.locator('#confirm-dialog-title')).toContainText(`Close ${extra}`)
    await page.locator('.confirm-dialog button', { hasText: 'Close terminal' }).click()
    await expect(tabs).toHaveCount(2)

    // Ctrl+Tab / Ctrl+Shift+Tab and Alt+←→ cycle entries, returning to the group's remembered pane.
    await tabOf('Group 1').click()
    await expect(panes).toHaveCount(2)
    await expect(activeChip).toHaveText(second)
    await activeShell.focus()
    await page.keyboard.press('Control+Tab')
    await expect(panel.locator('.terminal-tab.active .terminal-tab-label')).toHaveText(third)
    await expect(panes).toHaveCount(1)
    await expect(panel.locator('.terminal-view:visible .xterm-helper-textarea')).toBeFocused()
    await page.keyboard.press('Control+Tab')
    await expect(panel.locator('.terminal-tab.active .terminal-tab-label')).toHaveText('Group 1')
    await expect(panes).toHaveCount(2)
    await expect(activeChip).toHaveText(second)
    await expect(activeShell).toBeFocused()
    await page.keyboard.press('Control+Shift+Tab')
    await expect(panel.locator('.terminal-tab.active .terminal-tab-label')).toHaveText(third)
    await expect(panel.locator('.terminal-view:visible .xterm-helper-textarea')).toBeFocused()
    // A standalone entry still switches entries with Alt+← instead of falling through to the shell.
    await page.keyboard.press('Alt+ArrowLeft')
    await expect(panel.locator('.terminal-tab.active .terminal-tab-label')).toHaveText('Group 1')
    await expect(activeChip).toHaveText(second)
    await expect(activeShell).toBeFocused()
    await page.keyboard.press('Alt+ArrowRight')
    await expect(panel.locator('.terminal-tab.active .terminal-tab-label')).toHaveText(third)
    await page.keyboard.press('Alt+ArrowLeft')
    await expect(panel.locator('.terminal-tab.active .terminal-tab-label')).toHaveText('Group 1')

    // Alt+Shift+Arrow moves between the group's panes only; a single tab leaves the key to the shell.
    await page.keyboard.press('Alt+Shift+ArrowLeft')
    await expect(activeChip).toHaveText(first)
    await expect(activeShell).toBeFocused()
    await page.keyboard.press('Alt+Shift+ArrowRight')
    await expect(activeChip).toHaveText(second)
    await expect(activeShell).toBeFocused()
    await tabOf(third).click()
    await page.locator('.terminal-view:visible .xterm-helper-textarea').focus()
    await page.keyboard.press('Alt+Shift+ArrowLeft')
    await expect(panel.locator('.terminal-tab.active .terminal-tab-label')).toHaveText(third)
    await expect(panel.locator('.terminal-view:visible .xterm-helper-textarea')).toBeFocused()

    // Ctrl+W in a group pane closes only that shell; the group collapses to the remaining member.
    await tabOf('Group 1').click()
    await expect(activeChip).toHaveText(second)
    await activeShell.focus()
    await page.keyboard.press('Control+w')
    await expect(page.locator('#confirm-dialog-title')).toContainText(`Close ${second}`)
    await page.locator('.confirm-dialog button', { hasText: 'Close terminal' }).click()
    await expect(tabs).toHaveCount(2)
    await expect(panel.locator('.terminal-tab-label')).toHaveText([first, third])
    await expect(panel.locator('.terminal-tab-split')).toHaveCount(0)
    await expect(panes).toHaveCount(1)
    await expect(panel.locator('.terminal-view:visible .xterm-helper-textarea')).toBeFocused()
})

test('closing the repo tab asks first, then kills its shells, and the other repo keeps working', async () => {
    // main repo (first tab) currently owns a shell; ops repo owns one too.
    const firstTab = page.locator('.repo-tab').first()
    const name = await firstTab.locator('.repo-tab-name').innerText()

    // Cancelling leaves the repo, and its shell, open.
    await firstTab.locator('.tab-close').click()
    await expect(page.locator('#confirm-dialog-title')).toContainText(`Close ${name}`)
    await page.locator('.confirm-dialog button', { hasText: 'Cancel' }).click()
    await expect(page.locator('.repo-tab')).toHaveCount(2)
    await expect(page.locator('.terminal-panel')).toHaveCount(2)

    await firstTab.locator('.tab-close').click()
    await page.locator('.confirm-dialog button', { hasText: 'Close repo' }).click()
    await expect(page.locator('.repo-tab')).toHaveCount(1)
    await expect(page.locator('.terminal-panel')).toHaveCount(1)
    await expect(page.locator('.terminal-panel:visible')).toHaveCount(1)
    // The surviving repo tab still badges its own shell.
    await expect(page.locator('.repo-tab .terminal-count-badge')).toHaveText('1')
})

test('the app-wide kill all lives in the palette only, and terminates every remaining shell', async () => {
    // No header button for it and no shortcut (too easy to fat-finger): app-wide kill-all ends shells
    // of repos that are not on screen, so it keeps one confirm-guarded home — the palette item. (The
    // repo tab menu's own kill is scoped to that tab and tested above.)
    await expect(page.locator('.terminal-panel:visible .icon-btn[title*="Kill every terminal"]')).toHaveCount(0)
    await page.keyboard.press('Control+p')
    await page
        .locator('.palette-item')
        .filter({ has: page.locator('.palette-label', { hasText: 'Terminal Kill All' }) })
        .click()
    await page.locator('.confirm-dialog button', { hasText: 'Kill all' }).click()
    await expect(page.locator('.terminal-panel')).toHaveCount(0)
    // With every shell gone the repo tab loses its badge too.
    await expect(page.locator('.repo-tab .terminal-count-icon')).toHaveCount(0)
})

test('the header ✕ closes every shell of its repo behind a confirm', async () => {
    await page.locator('.graph-terminal-btn').click()
    const panel = page.locator('.terminal-panel:visible')
    await panel.locator('.terminal-tab-add').click()
    await expect(panel.locator('.terminal-tab')).toHaveCount(2)

    await panel.locator('.diff-close-btn').click()
    await page.locator('.confirm-dialog button', { hasText: 'Close 2 terminals' }).click()
    await expect(page.locator('.terminal-panel')).toHaveCount(0)
})

test('Ctrl+` toggles the panel, and the palette kills everything', async () => {
    await page.keyboard.press('Control+`')
    await expect(page.locator('.terminal-panel')).toHaveCount(1)
    await page.waitForSelector('.terminal-view:visible .xterm', { timeout: 30_000 })

    await page.keyboard.press('Control+`')
    await expect(page.locator('.terminal-panel')).toBeHidden()

    // Showing again hands the keyboard back to the shell — type without clicking first.
    await page.keyboard.press('Control+`')
    await expect(page.locator('.terminal-view:visible .xterm-helper-textarea')).toBeFocused()

    // Double-Shift opens the palette from the shell too: xterm's helper textarea is exempt from the
    // text-field guard, while a key in between breaks the pending tap so capital letters can't fire it.
    await page.keyboard.press('Shift')
    await page.keyboard.press('Shift')
    await expect(page.locator('.palette-input')).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(page.locator('.palette-input')).toHaveCount(0)

    const shell = page.locator('.terminal-view:visible .xterm-helper-textarea')
    await shell.focus()
    await page.keyboard.press('Shift')
    await page.keyboard.press('a')
    await page.keyboard.press('Shift')
    await expect(page.locator('.palette-input')).toHaveCount(0)

    await page.keyboard.press('Control+p')
    await page
        .locator('.palette-item')
        .filter({ has: page.locator('.palette-label', { hasText: 'Terminal Kill All' }) })
        .click()
    await page.locator('.confirm-dialog button', { hasText: 'Kill all' }).click()
    await expect(page.locator('.terminal-panel')).toHaveCount(0)
})

test('Ctrl+` hands the keyboard back to a panel that is already on screen', async () => {
    // No shell yet: the first press opens the panel and lands in the shell.
    await page.keyboard.press('Control+`')
    await expect(page.locator('.terminal-view:visible .xterm-helper-textarea')).toBeFocused({ timeout: 30_000 })

    // The panel keeps running while the keyboard is elsewhere (a toast can float over the toolbar, so
    // focus the field's toggle directly).
    await page.locator('.commit-search-toggle').focus()
    await expect(page.locator('.commit-search-toggle')).toBeFocused()

    // One press takes the keyboard back to the shell instead of hiding the panel.
    await page.keyboard.press('Control+`')
    await expect(page.locator('.terminal-view:visible .xterm-helper-textarea')).toBeFocused()
    await expect(page.locator('.terminal-panel:visible')).toHaveCount(1)

    // From inside the panel the very same press is the plain hide again.
    await page.keyboard.press('Control+`')
    await expect(page.locator('.terminal-panel:visible')).toHaveCount(0)
})

test('a press on the panel header hands the keyboard back to the shell', async () => {
    await page.keyboard.press('Control+`')
    const panel = page.locator('.terminal-panel:visible')
    const shell = panel.locator('.terminal-view:visible .xterm-helper-textarea')
    await expect(shell).toBeFocused({ timeout: 30_000 })

    // Keyboard elsewhere in the app: the panel reads as unfocused (no teal edge, the shortcuts belong to the app).
    await page.locator('.commit-search-toggle').focus()
    expect(await panel.evaluate(el => el.matches(':focus-within'))).toBe(false)

    // The header's plain areas are not dead zones — the branch chip hands the keyboard back to the shell.
    await panel.locator('.branch-chip').click()
    await expect(shell).toBeFocused()
    expect(await panel.evaluate(el => el.matches(':focus-within'))).toBe(true)

    // A control keeps its own press: the font stepper must not pass the keyboard on (Tab through the header
    // would jump into a shell otherwise). A+ / A− cancel out, so the persisted size is left as it was.
    const [shrink, grow] = [panel.locator('.terminal-font-btn').first(), panel.locator('.terminal-font-btn').nth(1)]
    await grow.click()
    await expect(grow).toBeFocused()
    await shrink.click()
    await expect(shrink).toBeFocused()
    expect(await panel.evaluate(el => el.matches(':focus-within'))).toBe(true)

    // Leave the serial flow below where it expects it: the panel hidden, the shell still running.
    await page.keyboard.press('Control+`')
    await expect(page.locator('.terminal-panel:visible')).toHaveCount(0)
})

test('the header hide button hides the panel without killing the shell', async () => {
    await page.locator('.graph-terminal-btn').click()
    const panel = page.locator('.terminal-panel:visible')
    await expect(panel.locator('.terminal-tab-label')).toHaveText('cmd 1')

    await panel.locator('.icon-btn[title*="Hide panel"]').click()
    await expect(page.locator('.terminal-panel')).toBeHidden()

    // Hiding is not closing: the same shell session is there when the panel comes back.
    await page.locator('.graph-terminal-btn').click()
    await expect(panel.locator('.terminal-tab-label')).toHaveText('cmd 1')
    await runInTerminal('echo after-hide-ok', 'after-hide-ok')

    await page.keyboard.press('Control+p')
    await page
        .locator('.palette-item')
        .filter({ has: page.locator('.palette-label', { hasText: 'Terminal Kill All' }) })
        .click()
    await page.locator('.confirm-dialog button', { hasText: 'Kill all' }).click()
    await expect(page.locator('.terminal-panel')).toHaveCount(0)
})

test('the command palette toggles the panel and offers kill all', async () => {
    await page.keyboard.press('Control+p')
    await page
        .locator('.palette-item')
        .filter({ has: page.locator('.palette-label', { hasText: /^Terminal$/ }) })
        .click()
    await expect(page.locator('.terminal-panel')).toHaveCount(1)

    await page.keyboard.press('Control+p')
    await page
        .locator('.palette-item')
        .filter({ has: page.locator('.palette-label', { hasText: 'Terminal Kill All' }) })
        .click()
    await page.locator('.confirm-dialog button', { hasText: 'Kill all' }).click()
    await expect(page.locator('.terminal-panel')).toHaveCount(0)
})

test('Settings → Terminal picks the shell of new terminals and sizes the text live', async () => {
    await page.keyboard.press('Control+,')
    await page.locator('.settings-nav-item', { hasText: 'Terminal' }).click()

    // Three shells are offered (no `Default` chip); PowerShell 7 resolves to Command Prompt when
    // pwsh.exe is missing, which is what the resolved tab label reports.
    const chips = page.locator('.settings-segmented .segmented-btn')
    await expect(chips.filter({ hasText: 'Command Prompt' })).toHaveCount(1)
    await expect(chips.filter({ hasText: 'Windows PowerShell' })).toHaveCount(1)
    await expect(chips.filter({ hasText: 'PowerShell 7' })).toHaveCount(1)
    await expect(chips.filter({ hasText: 'Default' })).toHaveCount(0)

    let hasPwsh = false
    try {
        execFileSync('where', ['pwsh.exe'], { stdio: 'ignore' })
        hasPwsh = true
    } catch {}
    await chips.filter({ hasText: 'PowerShell 7' }).click()
    await page.locator('.tools-modal .commit-close-btn').click()
    await page.locator('.graph-terminal-btn').click()
    await expect(page.locator('.terminal-panel:visible .terminal-tab-label')).toHaveText(hasPwsh ? 'pwsh 1' : 'cmd 1')
    await page.locator('.terminal-panel:visible .diff-close-btn').click()
    await page.locator('.confirm-dialog button', { hasText: 'Close terminal' }).click()
    await expect(page.locator('.terminal-panel')).toHaveCount(0)

    await page.keyboard.press('Control+,')
    await page.locator('.settings-nav-item', { hasText: 'Terminal' }).click()
    await page.locator('.settings-segmented .segmented-btn', { hasText: 'Windows PowerShell' }).click()
    await page.locator('.tools-modal .commit-close-btn').click()

    // A terminal opened after the change uses the new shell; the setting survives the dialog.
    await page.locator('.graph-terminal-btn').click()
    await expect(page.locator('.terminal-panel:visible .terminal-tab-label')).toHaveText('powershell 1')

    // The font-size chips hit the same setting the panel's A− / A+ step, and open shells follow.
    const readUi = () => page.evaluate(() => JSON.parse(localStorage.getItem('ui') ?? '{}'))
    const sizeBefore = (await readUi()).terminalFontSize
    await page.keyboard.press('Control+,')
    await page.locator('.settings-nav-item', { hasText: 'Terminal' }).click()
    await page.locator('.settings-segmented .segmented-btn', { hasText: /^18$/ }).click()
    await page.locator('.tools-modal .commit-close-btn').click()
    expect((await readUi()).terminalFontSize).toBe(18)
    expect((await readUi()).terminalShell).toBe('powershell')
    expect(sizeBefore).not.toBe(18)

    await page.keyboard.press('Control+p')
    await page
        .locator('.palette-item')
        .filter({ has: page.locator('.palette-label', { hasText: 'Terminal Kill All' }) })
        .click()
    await page.locator('.confirm-dialog button', { hasText: 'Kill all' }).click()
    await expect(page.locator('.terminal-panel')).toHaveCount(0)
})

test('Settings → Terminal picks a font family with fallback to default', async () => {
    await page.keyboard.press('Control+,')
    await page.locator('.settings-nav-item', { hasText: 'Terminal' }).click()
    const readUi = () => page.evaluate(() => JSON.parse(localStorage.getItem('ui') ?? '{}'))

    // A preset chip persists the full stack (primary + Thai fallback). Exact labels: "Maple Mono" is a substring of
    // "Maple Mono NFM", so a hasText match would hit two chips.
    const pickPreset = async (label: string) => {
        await page.getByRole('button', { name: label, exact: true }).click()
        expect((await readUi()).terminalFontFamily).toContain(label)
        expect((await readUi()).terminalFontFamily).toContain('Leelawadee UI')
    }
    await pickPreset('JetBrains Mono')
    await pickPreset('Cascadia Code NF')
    await pickPreset('OpenMono Nerd')
    await pickPreset('JetBrainsMono NFM')
    await pickPreset('Maple Mono')
    await pickPreset('Maple Mono NFM')

    // Every chip carries an installed/missing dot; Consolas ships with every Windows, so it must read installed.
    const consolasChip = page.getByRole('button', { name: 'Consolas', exact: true })
    await expect(consolasChip.locator('.font-state-dot.installed')).toHaveCount(1)
    await expect(consolasChip).toHaveAttribute('title', 'Installed')

    // Custom input commits on Enter; an uninstalled face reports the fallback hint.
    const input = page.locator('.tools-modal input[placeholder="e.g. Fira Code"]')
    await input.fill('No Such Font On Earth')
    await input.press('Enter')
    expect((await readUi()).terminalFontFamily).toContain('No Such Font On Earth')
    await expect(page.getByText('Font not installed — using default.')).toBeVisible()
    await expect(page.locator('.settings-font-state.missing .font-state-dot.missing')).toHaveCount(1)

    // Reset restores the Consolas default behind a confirm.
    await page.locator('.tools-modal .settings-footer button', { hasText: 'Reset terminal' }).click()
    await page.locator('.confirm-dialog button', { hasText: 'Reset' }).click()
    expect((await readUi()).terminalFontFamily).toContain('Consolas')

    await page.locator('.tools-modal .commit-close-btn').click()
    await expect(page.locator('.tools-modal')).toHaveCount(0)
})

test('a repo stops at six shells', async () => {
    await page.locator('.graph-terminal-btn').click()
    const panel = page.locator('.terminal-panel:visible')
    await expect(panel.locator('.terminal-tab')).toHaveCount(1)

    await panel.locator('.terminal-tab-add').click()
    await expect(panel.locator('.terminal-tab')).toHaveCount(2)
    await panel.locator('.terminal-tab-add').click()
    await expect(panel.locator('.terminal-tab')).toHaveCount(3)
    await panel.locator('.terminal-tab-add').click()
    await expect(panel.locator('.terminal-tab')).toHaveCount(4)
    await panel.locator('.terminal-tab-add').click()
    await expect(panel.locator('.terminal-tab')).toHaveCount(5)
    await panel.locator('.terminal-tab-add').click()
    await expect(panel.locator('.terminal-tab')).toHaveCount(6)

    await expect(panel.locator('.terminal-tab-add')).toBeDisabled()
    await expect(panel.locator('.terminal-tab-add')).toHaveAttribute('title', 'Maximum 6 terminals per repo')
    await panel.locator('.terminal-tab-add').click({ force: true })
    await expect(panel.locator('.terminal-tab')).toHaveCount(6)

    // Ctrl+T at the cap is a silent no-op — no seventh tab, no toast.
    await page.keyboard.press('Control+t')
    await expect(panel.locator('.terminal-tab')).toHaveCount(6)
    await expect(page.locator('.toast', { hasText: 'Maximum' })).toHaveCount(0)

    await panel.locator('.diff-close-btn').click()
    await page.locator('.confirm-dialog button', { hasText: 'Close 6 terminals' }).click()
    await expect(page.locator('.terminal-panel')).toHaveCount(0)
})

test('the tab limit setting raises the cap, and lowering it keeps open shells', async () => {
    const readUi = () => page.evaluate(() => JSON.parse(localStorage.getItem('ui') ?? '{}'))

    // Settings → Terminal → Tabs: raise the per-repo cap to 8.
    await page.keyboard.press('Control+,')
    await page.locator('.settings-nav-item', { hasText: 'Terminal' }).click()
    await page.locator('.settings-segmented .segmented-btn', { hasText: /^8$/ }).click()
    expect((await readUi()).terminalMaxTabs).toBe(8)
    await page.locator('.tools-modal .commit-close-btn').click()

    // Ctrl+T spawns up to the new cap, then goes silent like the default one does.
    await page.locator('.graph-terminal-btn').click()
    const panel = page.locator('.terminal-panel:visible')
    // oxlint-disable no-await-in-loop -- each press must land before the next tab count is checked
    for (let count = 2; count <= 8; count++) {
        await page.keyboard.press('Control+t')
        await expect(panel.locator('.terminal-tab')).toHaveCount(count)
    }
    // oxlint-enable no-await-in-loop
    await expect(panel.locator('.terminal-tab-add')).toBeDisabled()
    await expect(panel.locator('.terminal-tab-add')).toHaveAttribute('title', 'Maximum 8 terminals per repo')
    await page.keyboard.press('Control+t')
    await expect(panel.locator('.terminal-tab')).toHaveCount(8)

    // Lowering the limit back to 6 must not kill anything — the eight shells keep running, the panel
    // just refuses to add a ninth until the count drops below the limit again.
    await page.keyboard.press('Control+,')
    await page.locator('.settings-nav-item', { hasText: 'Terminal' }).click()
    await page.locator('.settings-segmented .segmented-btn', { hasText: /^6$/ }).click()
    expect((await readUi()).terminalMaxTabs).toBe(6)
    await page.locator('.tools-modal .commit-close-btn').click()
    await expect(panel.locator('.terminal-tab')).toHaveCount(8)
    await expect(panel.locator('.terminal-tab-add')).toBeDisabled()
    await page.keyboard.press('Control+t')
    await expect(panel.locator('.terminal-tab')).toHaveCount(8)

    await panel.locator('.diff-close-btn').click()
    await page.locator('.confirm-dialog button', { hasText: 'Close 8 terminals' }).click()
    await expect(page.locator('.terminal-panel')).toHaveCount(0)
})

test('Ctrl+T opens a shell and adds terminal tabs', async () => {
    await page.locator('.graph-terminal-btn').click()
    const panel = page.locator('.terminal-panel:visible')
    await expect(panel.locator('.terminal-tab')).toHaveCount(1)

    // Ctrl+T spawns a tab (no `+` click) and makes it the active one.
    await page.keyboard.press('Control+t')
    await expect(panel.locator('.terminal-tab')).toHaveCount(2)
    await expect(panel.locator('.terminal-tab').nth(1)).toHaveClass(/active/)
    await page.keyboard.press('Control+t')
    await expect(panel.locator('.terminal-tab')).toHaveCount(3)

    // With the panel hidden, the shortcut brings it back with the new shell on screen.
    await panel.locator('.icon-btn[title*="Hide panel"]').click()
    await expect(page.locator('.terminal-panel')).toBeHidden()
    await page.keyboard.press('Control+t')
    await expect(page.locator('.terminal-panel')).toBeVisible()
    await expect(panel.locator('.terminal-tab')).toHaveCount(4)
    await expect(panel.locator('.terminal-tab').nth(3)).toHaveClass(/active/)

    await panel.locator('.diff-close-btn').click()
    await page.locator('.confirm-dialog button', { hasText: 'Close 4 terminals' }).click()
    await expect(page.locator('.terminal-panel')).toHaveCount(0)
})

test('terminal tab shortcuts cycle the focused tabs and wrap around', async () => {
    await page.locator('.graph-terminal-btn').click()
    const panel = page.locator('.terminal-panel:visible')
    await page.keyboard.press('Control+t')
    await page.keyboard.press('Control+t')
    await expect(panel.locator('.terminal-tab')).toHaveCount(3)

    // Ctrl+T leaves the keyboard in the newest shell, so the presses below come from inside the panel.
    const shell = page.locator('.terminal-view:visible .xterm-helper-textarea')
    await expect(shell).toBeFocused()
    await expect(panel.locator('.terminal-tab').nth(2)).toHaveClass(/active/)

    // Third tab → first (wrap), then forward one a press, keyboard staying in the shell.
    await page.keyboard.press('Control+Tab')
    await expect(panel.locator('.terminal-tab').nth(0)).toHaveClass(/active/)
    await expect(shell).toBeFocused()
    await page.keyboard.press('Control+Tab')
    await expect(panel.locator('.terminal-tab').nth(1)).toHaveClass(/active/)

    // Ctrl+Shift+Tab walks the other way, wrapping from the first back to the last.
    await page.keyboard.press('Control+Shift+Tab')
    await expect(panel.locator('.terminal-tab').nth(0)).toHaveClass(/active/)
    await page.keyboard.press('Control+Shift+Tab')
    await expect(panel.locator('.terminal-tab').nth(2)).toHaveClass(/active/)
    await expect(shell).toBeFocused()

    // Alt+→ / Alt+← are the arrow twins and wrap the same way.
    await page.keyboard.press('Alt+ArrowRight')
    await expect(panel.locator('.terminal-tab').nth(0)).toHaveClass(/active/)
    await page.keyboard.press('Alt+ArrowLeft')
    await expect(panel.locator('.terminal-tab').nth(2)).toHaveClass(/active/)
    await expect(shell).toBeFocused()

    // Alt+Shift+arrows are split-pane navigation only: a single pane leaves the key to the shell (no tab switch).
    await page.keyboard.press('Alt+Shift+ArrowRight')
    await expect(panel.locator('.terminal-tab').nth(2)).toHaveClass(/active/)
    await page.keyboard.press('Alt+Shift+ArrowLeft')
    await expect(panel.locator('.terminal-tab').nth(2)).toHaveClass(/active/)
    await expect(shell).toBeFocused()

    // With the keyboard outside the panel none of the combos is the app's — the active tab must not move.
    // A toast from the previous tests can still float over the toolbar, so focus the field's toggle directly.
    await page.locator('.commit-search-toggle').focus()
    await page.keyboard.press('Control+Tab')
    await page.keyboard.press('Control+Shift+Tab')
    await page.keyboard.press('Alt+ArrowRight')
    await page.keyboard.press('Alt+ArrowLeft')
    await page.keyboard.press('Alt+Shift+ArrowRight')
    await page.keyboard.press('Alt+Shift+ArrowLeft')
    await page.keyboard.press('Alt+Shift+ArrowUp')
    await page.keyboard.press('Alt+Shift+ArrowDown')
    await expect(panel.locator('.terminal-tab').nth(2)).toHaveClass(/active/)
    await expect(page.locator('.terminal-panel:visible')).toHaveCount(1)

    await panel.locator('.diff-close-btn').click()
    await page.locator('.confirm-dialog button', { hasText: 'Close 3 terminals' }).click()
    await expect(page.locator('.terminal-panel')).toHaveCount(0)
})

test('Alt+Shift+arrows move between the active group’s panes in every direction, independent of the shell order', async () => {
    // Four shells, three of them grouped as [1 | 3 / 2]: the visual order and the shell creation order differ.
    await page.locator('.graph-terminal-btn').click()
    const panel = page.locator('.terminal-panel:visible')
    await page.keyboard.press('Control+t')
    await page.keyboard.press('Control+t')
    await page.keyboard.press('Control+t')
    await expect(panel.locator('.terminal-tab')).toHaveCount(4)

    const tabs = panel.locator('.terminal-tab')
    const panes = panel.locator('.terminal-pane:visible')
    const [one, two, three, four] = (await panel.locator('.terminal-tab-label').allTextContents()).map(label => label.trim()) as [
        string,
        string,
        string,
        string,
    ]
    const paneOf = (name: string) => panel.locator('.terminal-pane', { has: page.locator('.terminal-pane-label', { hasText: name }) })
    const tabOf = (name: string) => panel.locator('.terminal-tab', { has: page.locator('.terminal-tab-label', { hasText: name }) })
    const activePane = panel.locator('.terminal-pane.active-pane .terminal-pane-label')
    const activeTab = panel.locator('.terminal-tab.active .terminal-tab-label')
    const views = panel.locator('.terminal-views')

    // Start from tab 1 alone, so the group is built around it (tab 4 stays outside it).
    await tabs.first().click()
    await expect(panes).toHaveCount(1)

    // Drop shell 3 on the right edge of shell 1, then shell 2 under shell 3: [1 | 3 / 2].
    const viewsBox = (await views.boundingBox())!
    await tabs.nth(2).dragTo(views, { targetPosition: { x: viewsBox.width * 0.85, y: viewsBox.height / 2 } })
    await expect(panes).toHaveCount(2)
    await expect(tabs).toHaveCount(3)
    const threeBox = (await paneOf(three).boundingBox())!
    await tabs.nth(1).dragTo(paneOf(three), { targetPosition: { x: threeBox.width / 2, y: threeBox.height * 0.85 } })
    await expect(panes).toHaveCount(3)
    await expect(activePane).toHaveText(two)
    await expect(tabs).toHaveCount(2)

    // Only the group pill carries the split badge; the standalone shell 4 does not.
    await expect(panel.locator('.terminal-tab-split')).toHaveCount(1)
    const groupTab = panel.locator('.terminal-tab', { has: page.locator('.terminal-tab-split') })
    await expect(groupTab.locator('.terminal-tab-split')).toHaveCount(1)
    await expect(tabOf(four).locator('.terminal-tab-split')).toHaveCount(0)

    // Left from the bottom-right pane reaches the tall left pane instead of cycling to another entry.
    await page.keyboard.press('Alt+Shift+ArrowLeft')
    await expect(activePane).toHaveText(one)
    await expect(activeTab).toHaveText('Group 1')
    // Right from the left pane picks the top-right pane on a tie, not shell 2 (bottom-right).
    await page.keyboard.press('Alt+Shift+ArrowRight')
    await expect(activePane).toHaveText(three)
    // Stacked panes walk with Up/Down.
    await page.keyboard.press('Alt+Shift+ArrowDown')
    await expect(activePane).toHaveText(two)
    // The tall left pane reaches both right-hand halves too.
    await page.keyboard.press('Alt+Shift+ArrowLeft')
    await expect(activePane).toHaveText(one)
    await page.keyboard.press('Alt+Shift+ArrowDown')
    await expect(activePane).toHaveText(two)
    await page.keyboard.press('Alt+Shift+ArrowUp')
    await expect(activePane).toHaveText(three)
    await expect(panes).toHaveCount(3)

    // At the group's right edge Alt+Shift+→ stays in the group; Alt+→ still cycles entries.
    await page.keyboard.press('Alt+Shift+ArrowRight')
    await expect(activePane).toHaveText(three)
    await expect(panes).toHaveCount(3)
    await page.keyboard.press('Alt+ArrowRight')
    await expect(activeTab).toHaveText(four)
    await expect(panes).toHaveCount(1)
    await expect(panel.locator('.terminal-view:visible .xterm-helper-textarea')).toBeFocused()
    // Going back to the group restores its remembered pane and the full split.
    await page.keyboard.press('Alt+ArrowLeft')
    await expect(activeTab).toHaveText('Group 1')
    await expect(activePane).toHaveText(three)
    await expect(panes).toHaveCount(3)
    await expect(panel.locator('.terminal-pane.active-pane .xterm-helper-textarea')).toBeFocused()

    await panel.locator('.diff-close-btn').click()
    await page.locator('.confirm-dialog button', { hasText: 'Close 4 terminals' }).click()
    await expect(page.locator('.terminal-panel')).toHaveCount(0)
})

test('a tab dragged into a group keeps its prompt, and a narrow pane reflows it instead of cutting it', async () => {
    // A hidden terminal (display: none while another tab is on screen) pauses xterm's renderer and defers the DOM resize,
    // and the reveal fit measures the still-stale screen box. The bogus single-digit grid that produced trimmed the
    // prompt line, and the bundled conpty.dll never repaints on resize, so the cut stayed for good. A 1000px window
    // makes the split pane narrower than the fixture cwd prompt, so the old code truncated it every time.
    const originalSize = await handle.app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.getSize())
    await handle.app.evaluate(({ BrowserWindow }) => {
        BrowserWindow.getAllWindows()[0]?.setSize(1000, 760)
    })
    try {
        await page.locator('.graph-terminal-btn').click()
        const panel = page.locator('.terminal-panel:visible')
        const tabs = panel.locator('.terminal-tab')
        const panes = panel.locator('.terminal-pane:visible')
        const views = panel.locator('.terminal-views')
        /** A pane's text with its wrapped rows joined — one prompt string regardless of the pane's width. */
        const paneText = (pane: Locator) =>
            pane.locator('.xterm-rows > div').evaluateAll(rows =>
                rows
                    .map(row => row.textContent ?? '')
                    .join('')
                    .trimEnd()
            )
        const visibleText = () => paneText(panel.locator('.terminal-pane:visible'))

        await expect(tabs).toHaveCount(1)
        await expect.poll(visibleText, { timeout: 30_000 }).toContain('>')
        const prompt = await visibleText()
        const target = ((await tabs.first().locator('.terminal-tab-label').textContent()) ?? '').trim()

        // A fresh shell (the padded tab), shown full width first, then hidden when the first tab is switched back to.
        await panel.locator('.terminal-tab-add').click()
        await expect(tabs).toHaveCount(2)
        const added = ((await tabs.nth(1).locator('.terminal-tab-label').textContent()) ?? '').trim()
        await expect.poll(visibleText, { timeout: 30_000 }).toBe(prompt)
        await tabs.first().click()
        await expect(panes).toHaveCount(1)

        // Drag the hidden tab onto the right edge: it is revealed at half the panel width, narrower than the prompt.
        const viewsBox = (await views.boundingBox())!
        await tabs.nth(1).dragTo(views, { targetPosition: { x: viewsBox.width * 0.85, y: viewsBox.height / 2 } })
        await expect(panes).toHaveCount(2)
        const paneOf = (name: string) =>
            panel.locator('.terminal-pane', { has: page.locator('.terminal-pane-label', { hasText: name }) })
        const dragged = paneOf(added)
        await expect.poll(() => paneText(dragged)).toBe(prompt)
        // The settle refits after the reveal must not trim it either.
        await page.waitForTimeout(500)
        expect(await paneText(dragged)).toBe(prompt)

        // Squeezing a pane narrower than the prompt (splitter to the 20% bound) wraps it instead of cutting it;
        // widening back (double-click = 50%) rejoins the same full prompt.
        const splitter = panel.locator('.terminal-pane-splitter.col')
        await expect(splitter).toHaveAttribute('aria-valuenow', '50')
        const handle = (await splitter.boundingBox())!
        await page.mouse.move(handle.x + handle.width / 2, handle.y + handle.height / 2)
        await page.mouse.down()
        await page.mouse.move(handle.x - 600, handle.y + handle.height / 2, { steps: 8 })
        await page.mouse.up()
        await expect.poll(async () => Number(await splitter.getAttribute('aria-valuenow'))).toBeLessThanOrEqual(25)
        const narrowPane = paneOf(target)
        await expect.poll(() => paneText(narrowPane)).toBe(prompt)
        await splitter.dblclick()
        await expect(splitter).toHaveAttribute('aria-valuenow', '50')
        await expect.poll(() => paneText(narrowPane)).toBe(prompt)
        await expect.poll(() => paneText(dragged)).toBe(prompt)

        // Leave the panel closed for the serial tests below.
        await panel.locator('.diff-close-btn').click()
        await page.locator('.confirm-dialog button', { hasText: 'Close 2 terminals' }).click()
        await expect(page.locator('.terminal-panel')).toHaveCount(0)
    } finally {
        await handle.app.evaluate(({ BrowserWindow }, size) => {
            BrowserWindow.getAllWindows()[0]?.setSize(size[0]!, size[1]!)
        }, originalSize)
    }
})

test('the splitter resizes the panel height, and the shell follows', async () => {
    await page.locator('.graph-terminal-btn').click()
    const panel = page.locator('.terminal-panel:visible')
    await page.waitForSelector('.terminal-view .xterm', { timeout: 30_000 })
    const before = await panel.boundingBox()

    const splitter = await page.locator('.terminal-splitter').boundingBox()
    await page.mouse.move(splitter.x + splitter.width / 2, splitter.y + splitter.height / 2)
    await page.mouse.down()
    // Pull the top edge upward — the panel grows.
    await page.mouse.move(splitter.x + splitter.width / 2, splitter.y - 90, { steps: 10 })
    await page.mouse.up()
    await page.waitForTimeout(600)

    const after = await panel.boundingBox()
    expect(Math.round(after.height - before.height)).toBeGreaterThan(60)
    // A shorter panel means fewer rows: the pty was resized, not just the box painted.
    const rows = await page.evaluate(() => {
        const term = document.querySelector('.terminal-view:not([style*="display: none"]) .xterm-rows')
        return term?.children.length ?? 0
    })
    expect(rows).toBeGreaterThan(0)

    await runInTerminal('echo after-resize-ok', 'after-resize-ok')
    await panel.locator('.diff-close-btn').click()
    await page.locator('.confirm-dialog button', { hasText: 'Close terminal' }).click()
    await expect(page.locator('.terminal-panel')).toHaveCount(0)
})

test('the splitter reaches the full-mode height and stays a docked strip', async () => {
    await page.locator('.graph-terminal-btn').click()
    const panel = page.locator('.terminal-panel:visible')
    await page.waitForSelector('.terminal-view:visible .xterm', { timeout: 30_000 })

    // The cap is the full-height overlay's own box: 60px top edge (under the tab bar) + 6px bottom frame.
    const cap = await page.evaluate(() => Math.max(160, window.innerHeight - 66))
    const splitter = page.locator('.terminal-splitter')
    await expect(splitter).toHaveAttribute('aria-valuemax', String(cap))

    const start = await splitter.boundingBox()
    const x = start.x + start.width / 2
    await page.mouse.move(x, start.y + start.height / 2)
    await page.mouse.down()
    await page.mouse.move(x, 0, { steps: 10 })
    await page.mouse.up()

    // Dragging to the top stops at the overlay's height but never switches mode: no teleport overlay,
    // the handle is still there.
    const grown = await panel.boundingBox()
    expect(Math.round(grown.height)).toBeGreaterThanOrEqual(cap - 2)
    await expect(panel).not.toHaveClass(/terminal-overlay/)
    await expect(page.locator('.terminal-splitter')).toHaveCount(1)

    // Drag back down so the serial tests below still see a graph they can click.
    const top = await splitter.boundingBox()
    await page.mouse.move(x, top.y + top.height / 2)
    await page.mouse.down()
    await page.mouse.move(x, top.y + top.height / 2 + (cap - 400), { steps: 10 })
    await page.mouse.up()
    expect((await panel.boundingBox()).height).toBeLessThan(cap - 40)

    await panel.locator('.diff-close-btn').click()
    await page.locator('.confirm-dialog button', { hasText: 'Close terminal' }).click()
    await expect(page.locator('.terminal-panel')).toHaveCount(0)
})

test('split shells get only their own output, and both splitters keep the shells out of a drag', async () => {
    await page.locator('.graph-terminal-btn').click()
    const panel = page.locator('.terminal-panel:visible')
    const tabs = panel.locator('.terminal-tab')
    const panes = panel.locator('.terminal-pane:visible')
    const views = panel.locator('.terminal-views')
    await page.waitForSelector('.terminal-view:visible .xterm', { timeout: 30_000 })

    await panel.locator('.terminal-tab-add').click()
    await expect(tabs).toHaveCount(2)
    // The "Starting shell…" hint goes once each prompt draws — the visible-text check runs only until then.
    await expect(panel.locator('.terminal-starting')).toHaveCount(0, { timeout: 30_000 })
    const [leftName, rightName] = (await panel.locator('.terminal-tab-label').allTextContents()).map(name => name.trim())
    await tabs.first().click()
    const viewsBox = (await views.boundingBox())!
    await tabs.nth(1).dragTo(views, { targetPosition: { x: viewsBox.width * 0.85, y: viewsBox.height / 2 } })
    await expect(panes).toHaveCount(2)
    await expect(tabs).toHaveCount(1)
    const paneOf = (name: string) =>
        panel.locator('.terminal-pane', { has: page.locator('.terminal-pane-label', { hasText: name }) })

    // Output is routed by terminal id: a command typed into the right shell never shows up in the left one.
    await paneOf(rightName).locator('.xterm-helper-textarea').focus()
    await page.keyboard.type('echo routed-right-only')
    await page.keyboard.press('Enter')
    await expect(paneOf(rightName).locator('.xterm-screen')).toContainText('routed-right-only', { timeout: 30_000 })
    await expect(paneOf(leftName).locator('.xterm-screen')).not.toContainText('routed-right-only')

    /** A point well inside the right shell, re-read because both drags move the panes. */
    const shellPoint = async () => {
        const box = (await views.boundingBox())!
        return { x: box.x + box.width * 0.9, y: box.y + box.height * 0.6 }
    }
    /** What the page looks like at `point`: the drag lock on <body>, and whether a press there would reach xterm. */
    const dragState = (point: { x: number; y: number }) =>
        page.evaluate(({ x, y }) => {
            const panesIgnorePointer = [...document.querySelectorAll<HTMLElement>('.terminal-pane')].every(
                pane => getComputedStyle(pane).pointerEvents === 'none'
            )
            return {
                resizing: document.body.classList.contains('terminal-resizing'),
                cursor: document.body.style.cursor,
                userSelect: document.body.style.userSelect,
                panesIgnorePointer,
                hitsShell: !!document.elementFromPoint(x, y)?.closest('.xterm'),
            }
        }, point)
    const idle = { resizing: false, cursor: '', userSelect: '', panesIgnorePointer: false, hitsShell: true }

    // Control: at rest the probe point lands in xterm, so the mid-drag `hitsShell: false` below means something.
    expect(await dragState(await shellPoint())).toEqual(idle)

    // Pane splitter: while it is dragged the shells ignore the pointer and the cursor stays a resize arrow.
    const splitter = panel.locator('.terminal-pane-splitter.col')
    await expect(splitter).toHaveAttribute('aria-valuenow', '50')
    const leftBefore = (await paneOf(leftName).boundingBox())!
    const line = (await splitter.boundingBox())!
    const lineY = line.y + line.height / 2
    await page.mouse.move(line.x + line.width / 2, lineY)
    await page.mouse.down()
    await page.mouse.move(line.x + line.width / 2 + 120, lineY, { steps: 8 })
    expect(await dragState(await shellPoint())).toEqual({
        resizing: true,
        cursor: 'col-resize',
        userSelect: 'none',
        panesIgnorePointer: true,
        hitsShell: false,
    })
    await page.mouse.up()
    expect(await dragState(await shellPoint())).toEqual(idle)
    await expect(splitter).not.toHaveAttribute('aria-valuenow', '50')
    await expect.poll(async () => (await paneOf(leftName).boundingBox())!.width).toBeGreaterThan(leftBefore.width + 60)

    // The docked strip's height handle: dragging it down crosses the shells, which ignore the pointer too.
    const handleBox = (await page.locator('.terminal-splitter').boundingBox())!
    const handleX = (await shellPoint()).x
    await page.mouse.move(handleX, handleBox.y + handleBox.height / 2)
    await page.mouse.down()
    await page.mouse.move(handleX, handleBox.y + 60, { steps: 6 })
    expect(await dragState(await shellPoint())).toEqual({
        resizing: true,
        cursor: 'row-resize',
        userSelect: 'none',
        panesIgnorePointer: true,
        hitsShell: false,
    })
    await page.mouse.up()
    expect(await dragState(await shellPoint())).toEqual(idle)

    // A shell that exits on its own drops just its tab — no confirm — and the other shell keeps working.
    await paneOf(rightName).locator('.xterm-helper-textarea').focus()
    await page.keyboard.type('exit')
    await page.keyboard.press('Enter')
    await expect(tabs).toHaveCount(1, { timeout: 30_000 })
    await expect(page.locator('.confirm-dialog')).toHaveCount(0)
    await expect
        .poll(async () => (await panel.locator('.terminal-tab-label').allTextContents()).map(label => label.trim()))
        .toEqual([leftName])
    await runInTerminal('echo survivor-ok', 'survivor-ok')

    await panel.locator('.diff-close-btn').click()
    await page.locator('.confirm-dialog button', { hasText: 'Close terminal' }).click()
    await expect(page.locator('.terminal-panel')).toHaveCount(0)
})

/** 8×8 gradient PNG — an inline-image payload small enough to hand to the addon in one chunk. */
const TINY_PNG_BASE64 =
    'iVBORw0KGgoAAAANSUhEUgAAAAgAAAAICAIAAABLbSncAAAAbUlEQVR4nA3NgQAAMAwDwaAEpShFKUohHiAoRdlO4CRhUaLFiBURJyRjU6bNmDUxZ6TCRRVdTLFFiiukxk013UyzTZprpMFDDT3MsEOGm38sXmrpZZZdstz+IzhU6DBhQ8LlH4ePOvqYY48cdzzNxmUBnNw6XgAAAABJRU5ErkJggg=='

test('inline images land below the text rows', async () => {
    // Start from a closed panel like the neighbouring tests: the button spawns the shell.
    await page.locator('.graph-terminal-btn').click()
    await page.waitForSelector('.terminal-view:visible .xterm-screen', { timeout: 30_000 })

    // The terminal ids are per-session and this file has spawned plenty of shells, so read the live
    // one off the pty traffic instead of guessing: every chunk the main process forwards is tagged
    // with the id of the shell that produced it.
    await handle.app.evaluate(({ BrowserWindow }) => {
        const contents = BrowserWindow.getAllWindows()[0].webContents
        const spy = globalThis as unknown as { __terminalId: string | null }
        spy.__terminalId = null
        const original = contents.send.bind(contents)
        contents.send = ((channel: string, payload?: { terminalId?: string }) => {
            if (channel === 'terminal:data' && payload?.terminalId) spy.__terminalId = payload.terminalId
            return original(channel, payload)
        }) as typeof contents.send
    })
    await runInTerminal('echo image-id-probe', 'image-id-probe')
    const terminalId = await handle.app.evaluate(() => (globalThis as unknown as { __terminalId: string | null }).__terminalId)
    expect(terminalId).toBeTruthy()

    // Hand the addon an iTerm-IIP payload through that id.
    const png = Buffer.from(TINY_PNG_BASE64, 'base64')
    const osc = `\u001b]1337;File=inline=1;width=10;preserveAspectRatio=1;size=${png.length}:${TINY_PNG_BASE64}\u0007`
    await handle.app.evaluate(
        ({ BrowserWindow }, payload) => {
            BrowserWindow.getAllWindows()[0].webContents.send('terminal:data', payload)
        },
        { terminalId, repoPath: fx.mainRepo, data: osc }
    )

    // The addon draws into its own canvas; modern-ui.css must keep it visible and under the rows —
    // a hidden layer (or one above the text) is exactly the regression this pins.
    const layer = page.locator('.terminal-view:visible .xterm-image-layer').first()
    await expect(layer).toBeVisible({ timeout: 15_000 })
    const geometry = await layer.evaluate(el => {
        const rows = el.parentElement?.querySelector('.xterm-rows')
        return {
            layerZ: Number(getComputedStyle(el).zIndex),
            rowsZ: rows ? Number(getComputedStyle(rows).zIndex) : Number.NaN,
            width: (el as HTMLCanvasElement).width,
            height: (el as HTMLCanvasElement).height,
        }
    })
    expect(geometry.width).toBeGreaterThan(0)
    expect(geometry.height).toBeGreaterThan(0)
    expect(geometry.layerZ).toBeLessThan(geometry.rowsZ)

    // Leave the next test the closed panel it expects.
    await page.locator('.terminal-panel:visible .diff-close-btn').click()
    await page.locator('.confirm-dialog button', { hasText: 'Close terminal' }).click()
    await expect(page.locator('.terminal-panel')).toHaveCount(0)
})

test('Ctrl+click opens a printed URL through the OS browser bridge, a plain click does not', async () => {
    // Swap the main-process opener for a recorder: the real one launches the machine's default
    // browser, and this test only needs to see the URL arrive at `app:openExternal`.
    await handle.app.evaluate(({ shell }) => {
        const g = globalThis as unknown as { __openedLinks: string[] }
        g.__openedLinks = []
        shell.openExternal = (url: string) => {
            g.__openedLinks.push(url)
            return Promise.resolve()
        }
    })

    await page.locator('.graph-terminal-btn').click()
    await page.waitForSelector('.terminal-view:visible .xterm', { timeout: 30_000 })
    const url = 'http://localhost:3000/git-cano-link-ok'
    await runInTerminal(`echo ${url}`, url)

    // The echoed command line carries the URL too; only the row without `echo` is its output.
    const rows = page.locator('.terminal-view:visible .xterm-rows > div').filter({ hasText: url }).filter({ hasNotText: 'echo' })
    await expect(rows).toHaveCount(1)
    const row = rows.first()

    // A plain click stays a selection — xterm core would activate the link, the handler refuses.
    // `force` skips Playwright's hit-target check: xterm's own layering puts `.xterm-screen` over
    // the row divs, and the linkifier listens on that screen element.
    await row.click({ position: { x: 24, y: 8 }, force: true })
    await page.waitForTimeout(400)
    expect(await handle.app.evaluate(() => (globalThis as unknown as { __openedLinks: string[] }).__openedLinks)).toEqual([])

    await row.click({ position: { x: 24, y: 8 }, modifiers: ['Control'], force: true })
    await expect.poll(() => handle.app.evaluate(() => (globalThis as unknown as { __openedLinks: string[] }).__openedLinks)).toEqual([url])
    // No Electron window may appear: the addon's default `window.open` handler must never run.
    expect(handle.app.windows()).toHaveLength(1)

    await page.locator('.terminal-panel:visible .diff-close-btn').click()
    await page.locator('.confirm-dialog button', { hasText: 'Close terminal' }).click()
    await expect(page.locator('.terminal-panel')).toHaveCount(0)
})

test('Alt+F4 in the focused terminal closes the panel instead of the window', async () => {
    await page.locator('.graph-terminal-btn').click()
    const panel = page.locator('.terminal-panel:visible')
    await expect(panel.locator('.terminal-tab')).toHaveCount(1)
    const shell = page.locator('.terminal-view:visible .xterm-helper-textarea')
    await shell.focus()
    expect(await panel.evaluate(el => el.matches(':focus-within'))).toBe(true)

    // The header ✕'s keyboard twin: the confirm appears and the window stays open. Cancelling hands
    // the keyboard back to the shell, so a second press still targets the panel.
    await page.keyboard.press('Alt+F4')
    await expect(page.locator('#confirm-dialog-title')).toContainText('Close terminal')
    await page.locator('.confirm-dialog button', { hasText: 'Cancel' }).click()
    await expect(shell).toBeFocused()
    await expect(panel.locator('.terminal-tab')).toHaveCount(1)

    await page.keyboard.press('Alt+F4')
    await page.locator('.confirm-dialog button', { hasText: 'Close terminal' }).click()
    await expect(page.locator('.terminal-panel')).toHaveCount(0)

    // Outside the panel the combo stays the OS's window-close gesture — a synthetic keydown proves
    // the guard without actually closing the test window.
    await page.evaluate(() =>
        window.dispatchEvent(new KeyboardEvent('keydown', { key: 'F4', code: 'F4', altKey: true, bubbles: true, cancelable: true }))
    )
    await expect(page.locator('.confirm-dialog')).toHaveCount(0)
})

test('Ctrl+W closes the focused terminal tab behind a confirm, and the repo tab otherwise', async () => {
    await page.locator('.graph-terminal-btn').click()
    const panel = page.locator('.terminal-panel:visible')
    await panel.locator('.terminal-tab-add').click()
    await expect(panel.locator('.terminal-tab')).toHaveCount(2)

    // Keyboard in the shell: the panel reads as focused (the teal `:focus-within` edge, the same
    // condition the shortcut checks) and Ctrl+W belongs to the shell's tab.
    const shell = page.locator('.terminal-view:visible .xterm-helper-textarea')
    await shell.focus()
    expect(await panel.evaluate(el => el.matches(':focus-within'))).toBe(true)
    await page.locator('.commit-search-toggle').focus()
    expect(await panel.evaluate(el => el.matches(':focus-within'))).toBe(false)
    await shell.focus()

    const activeLabel = await panel.locator('.terminal-tab.active .terminal-tab-label').innerText()
    await page.keyboard.press('Control+w')
    await expect(page.locator('#confirm-dialog-title')).toContainText(`Close ${activeLabel}`)
    await page.locator('.confirm-dialog button', { hasText: 'Close terminal' }).click()
    await expect(panel.locator('.terminal-tab')).toHaveCount(1)

    // Cancelling keeps the shell alive and hands the keyboard back, so the next press still targets
    // the terminal tab instead of falling through to the repo tab behind it.
    await shell.focus()
    await page.keyboard.press('Control+w')
    await page.locator('.confirm-dialog button', { hasText: 'Cancel' }).click()
    await expect(shell).toBeFocused()
    await expect(panel.locator('.terminal-tab')).toHaveCount(1)

    // The last shell takes the panel down with it — focus lands nowhere near a terminal.
    await page.keyboard.press('Control+w')
    await page.locator('.confirm-dialog button', { hasText: 'Close terminal' }).click()
    await expect(page.locator('.terminal-panel')).toHaveCount(0)

    // Focus outside the terminal: Ctrl+W is the fixed repo-tab close again, behind the repo confirm.
    await page.locator('.commit-search-toggle').focus()
    await page.keyboard.press('Control+w')
    await page.locator('.confirm-dialog button', { hasText: 'Close repo' }).click()
    await expect(page.locator('.repo-tab')).toHaveCount(0)
})

test.describe('workspace switches', () => {
    let wsHandle: AppHandle
    let wsPage: Page

    test.beforeAll(async () => {
        // Main holds mainRepo (which will get a shell); Alt holds a repo of its own.
        wsHandle = await launchApp([fx.mainRepo], { workspaces: { Alt: [fx.extraRepos[0]] } })
        wsPage = wsHandle.page
        await expect(wsPage.locator('.repo-tab')).toHaveCount(1)
    })

    test.afterAll(async () => {
        await wsHandle?.app.close()
    })

    test('shells of the workspace you left keep running and come back with their tabs', async () => {
        await wsPage.locator('.graph-terminal-btn').click()
        await wsPage.waitForSelector('.terminal-view .xterm', { timeout: 30_000 })
        const panel = wsPage.locator('.terminal-panel:visible')
        await panel.locator('.terminal-tab-add').click()
        await expect(panel.locator('.terminal-tab')).toHaveCount(2)

        // Switch to the other workspace — its repos own no shells, so nothing is on screen.
        await wsPage.locator('.workspace-btn').click()
        await wsPage.locator('.workspace-pop .workspace-item', { hasText: 'Alt' }).click()
        await expect(wsPage.locator('.repo-tab')).toHaveCount(1)
        await expect(wsPage.locator('.terminal-panel:visible')).toHaveCount(0)
        // The panels stay mounted (hidden), which is what keeps the PTYs alive.
        await expect(wsPage.locator('.terminal-panel')).toHaveCount(1)

        // Back to Main: the same tabs are there, and the shell still runs commands.
        await wsPage.locator('.workspace-btn').click()
        await wsPage.locator('.workspace-pop .workspace-item', { hasText: 'Main' }).click()
        await expect(wsPage.locator('.repo-tab')).toHaveCount(1)
        const back = wsPage.locator('.terminal-panel:visible')
        await expect(back.locator('.terminal-tab')).toHaveCount(2)

        await wsPage.locator('.terminal-view:visible .xterm-helper-textarea').focus()
        await wsPage.keyboard.type('echo alive-after-workspace-switch')
        await wsPage.keyboard.press('Enter')
        await expect(wsPage.locator('.terminal-view:visible .xterm-screen')).toContainText('alive-after-workspace-switch', {
            timeout: 30_000,
        })
    })

    test('a workspace switch hands the keyboard to a panel that was on screen', async () => {
        // Main still shows the previous test's panel; Alt owns no shell yet.
        if ((await wsPage.locator('.terminal-panel:visible').count()) === 0) {
            await wsPage.locator('.graph-terminal-btn').click()
            await wsPage.waitForSelector('.terminal-view:visible .xterm', { timeout: 30_000 })
        }

        await wsPage.locator('.workspace-btn').click()
        await wsPage.locator('.workspace-pop .workspace-item', { hasText: 'Alt' }).click()
        await expect(wsPage.locator('.repo-tab')).toHaveCount(1)
        await expect(wsPage.locator('.terminal-panel:visible')).toHaveCount(0)

        // Give Alt a panel of its own, then both workspaces have one on screen.
        await wsPage.locator('.graph-terminal-btn').click()
        await wsPage.waitForSelector('.terminal-view:visible .xterm', { timeout: 30_000 })
        await expect(wsPage.locator('.terminal-view:visible .xterm-helper-textarea')).toBeFocused()

        await wsPage.locator('.workspace-btn').click()
        await wsPage.locator('.workspace-pop .workspace-item', { hasText: 'Main' }).click()
        await expect(wsPage.locator('.repo-tab')).toHaveCount(1)
        await expect(wsPage.locator('.terminal-view:visible .xterm-helper-textarea')).toBeFocused()

        await wsPage.locator('.workspace-btn').click()
        await wsPage.locator('.workspace-pop .workspace-item', { hasText: 'Alt' }).click()
        await expect(wsPage.locator('.repo-tab')).toHaveCount(1)
        await expect(wsPage.locator('.terminal-view:visible .xterm-helper-textarea')).toBeFocused()

        // The target panel alone decides: leaving a repo/workspace with no visible panel still lands
        // the keyboard in the destination's shell (git-cano → repo-with-a-shell).
        await wsPage.locator('.terminal-panel:visible .terminal-hide-btn').click()
        await expect(wsPage.locator('.terminal-panel:visible')).toHaveCount(0)
        await wsPage.locator('.workspace-btn').click()
        await wsPage.locator('.workspace-pop .workspace-item', { hasText: 'Main' }).click()
        await expect(wsPage.locator('.repo-tab')).toHaveCount(1)
        await expect(wsPage.locator('.terminal-view:visible .xterm-helper-textarea')).toBeFocused()
    })
})
