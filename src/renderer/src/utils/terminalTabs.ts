import type { TerminalShell } from '@shared/types'

export interface TerminalTab {
    /** Stable id — also the pty key in the main process. */
    id: string
    /** Shell this tab was spawned with, used when the tab has no custom name. */
    shell: TerminalShell
    /** Short shell label ("cmd") resolved by the main process, never shown raw. */
    shellLabel: string
    /** Per-shell instance number, bound when the tab is created — see `nextTerminalNumber`. */
    number: number
    /** User-set tab name (double-click rename). Empty/null = derive from shell + number. */
    name: string | null
}

/**
 * Tab label: the user's rename wins, otherwise the shell name plus the tab's own number (cmd 1, cmd 2). The number belongs to the tab, not
 * to its slot — dragging a tab around, or closing its neighbour, never renames a live shell.
 */
export function terminalTabLabel(tab: TerminalTab): string {
    const custom = tab.name?.trim()
    return custom || `${tab.shellLabel} ${tab.number}`
}

/**
 * Number for a new tab: one past the highest its own shell already uses, so a live tab never changes label and the next shell of the same
 * kind always lands on a fresh number.
 */
export function nextTerminalNumber(tabs: TerminalTab[], shell: TerminalShell): number {
    let highest = 0
    for (const tab of tabs) if (tab.shell === shell && tab.number > highest) highest = tab.number
    return highest + 1
}

/** True when the repo can take one more shell — `max` is the per-repo cap from Settings → Terminal → Tabs. */
export function canAddTerminal(count: number, max: number): boolean {
    return count < max
}

/**
 * The tab after `activeId`, wrapping from the last back to the first (Ctrl+Tab while the panel has focus). Null when a press could not
 * change anything — fewer than two tabs, or an id that is no longer in the list — so callers treat it as a silent no-op.
 */
export function nextTerminalTabId(tabs: Pick<TerminalTab, 'id'>[], activeId: string | null): string | null {
    if (tabs.length < 2) return null
    const index = tabs.findIndex(tab => tab.id === activeId)
    if (index < 0) return null
    return tabs[(index + 1) % tabs.length]!.id
}

/**
 * The tab before `activeId`, wrapping from the first back to the last (Ctrl+Shift+Tab while the panel has focus). Same guards as the
 * forward walk, so a press that could not change anything stays a silent no-op.
 */
export function prevTerminalTabId(tabs: Pick<TerminalTab, 'id'>[], activeId: string | null): string | null {
    if (tabs.length < 2) return null
    const index = tabs.findIndex(tab => tab.id === activeId)
    if (index < 0) return null
    return tabs[(index - 1 + tabs.length) % tabs.length]!.id
}

/**
 * Moves one tab inside its list (drag-to-reorder). Bounds-guarded like the workspace reorder, so a stale drag target is ignored instead of
 * corrupting the list.
 */
export function moveTerminalTab<T>(tabs: T[], from: number, to: number): T[] {
    if (from === to || from < 0 || to < 0 || from >= tabs.length || to >= tabs.length) return tabs
    const next = [...tabs]
    const [moved] = next.splice(from, 1)
    next.splice(to, 0, moved)
    return next
}

/** How many shells the panel shows side by side — a 2×2 grid. Tabs past this stay on the strip. */
export const MAX_TERMINAL_PANES = 4

/** Adds a shell to the on-screen grid (a tab dropped on the views). No-op when it is already shown or the grid is full. */
export function addPane(paneIds: string[], id: string): string[] {
    if (paneIds.includes(id) || paneIds.length >= MAX_TERMINAL_PANES) return paneIds
    return [...paneIds, id]
}

/** Takes a shell off the grid. The last pane always stays — the panel never shows an empty grid. */
export function removePane(paneIds: string[], id: string): string[] {
    if (paneIds.length < 2 || !paneIds.includes(id)) return paneIds
    return paneIds.filter(paneId => paneId !== id)
}

/**
 * The grid after activating `id` (a tab click, Ctrl+Tab, a new shell). A split grid is kept as it is even when `id` is not part of it —
 * that tab is shown alone (see `visiblePanes`) and the split comes back once one of its shells is active again. Without a split, `id`
 * simply becomes the single pane.
 */
export function activatePane(paneIds: string[], id: string): string[] {
    if (paneIds.includes(id) || paneIds.length > 1) return paneIds
    return [id]
}

/** Shells actually on screen: the grid while the active tab is part of it, otherwise the active tab alone, full size. */
export function visiblePanes(paneIds: string[], activeId: string | null): string[] {
    if (!activeId || paneIds.includes(activeId)) return paneIds
    return [activeId]
}

/**
 * CSS `grid-area` of pane `index` in a grid of `count`. Tracks 1 and 3 hold panes, track 2 is the 6px splitter: two panes sit left |
 * right, four make a 2×2, and with three the last one spans the whole bottom row.
 */
export function paneGridArea(index: number, count: number): string {
    if (count < 2 || index === 0) return '1 / 1 / 2 / 2'
    if (index === 1) return '1 / 3 / 2 / 4'
    if (index === 2) return count === 3 ? '3 / 1 / 4 / 4' : '3 / 1 / 4 / 2'
    return '3 / 3 / 4 / 4'
}

/**
 * The pane above (`-1`) or below (`1`) the active one in the split grid (Alt+↑ / Alt+↓ while the panel has focus). Panes 0–1 are the top
 * row and 2–3 the bottom one (see `paneGridArea`); with three panes the bottom one spans both columns, so both top panes lead to it and it
 * leads back up to the left one. Null when there is no row in that direction — a side-by-side pair, a single pane, or an active tab shown
 * alone outside the split — so callers leave the key alone.
 */
export function verticalPaneId(paneIds: string[], activeId: string | null, direction: 1 | -1): string | null {
    const index = activeId ? paneIds.indexOf(activeId) : -1
    if (index < 0 || paneIds.length < 3) return null
    const onTopRow = index < 2
    if (direction === 1) {
        if (!onTopRow) return null
        return paneIds.length === 3 ? paneIds[2]! : paneIds[index + 2]!
    }
    return onTopRow ? null : paneIds[index - 2]!
}

/**
 * Which of the panel card's rounded bottom corners a split pane sits in (read from `paneGridArea`), so its
 * active ring can curve with the card instead of cutting the corner square. The top corners sit under the header.
 */
export function paneBottomCorners(index: number, count: number): { left: boolean; right: boolean } {
    const [, colStart, rowEnd, colEnd] = paneGridArea(index, count).split(' / ').map(Number)
    const lastRow = count > 2 ? 4 : 2
    const onBottomRow = rowEnd === lastRow
    return { left: onBottomRow && colStart === 1, right: onBottomRow && colEnd === 4 }
}

/** Splitter ratio bounds — neither pane may shrink below a fifth of the grid. */
export const MIN_PANE_RATIO = 0.2
export const MAX_PANE_RATIO = 0.8

export function clampPaneRatio(value: number): number {
    return Math.min(MAX_PANE_RATIO, Math.max(MIN_PANE_RATIO, value))
}

/** Swaps two panes' slots (dragging one pane's name chip onto another). Unknown ids leave the grid alone. */
export function swapPanes(paneIds: string[], a: string, b: string): string[] {
    const from = paneIds.indexOf(a)
    const to = paneIds.indexOf(b)
    if (from < 0 || to < 0 || from === to) return paneIds
    const next = [...paneIds]
    next[from] = b
    next[to] = a
    return next
}
