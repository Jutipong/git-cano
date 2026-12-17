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
    /** Title the program in the shell set (OSC 0/2, e.g. Claude Code), already cleaned by `cleanTerminalTitle`. */
    title?: string | null
}

/** Spinner glyphs a TUI puts in front of its title (Claude Code: `· ✢ ✳ ✶ ✻ ✽`, braille spinners). */
const TITLE_SPINNER_PREFIX = /^[\p{So}·\s]+/u
/**
 * The shell's own default title — ConPTY reports the exe path, and cmd shows `<exe path> - <command>` while one runs. An elevated
 * shell prefixes it with a localized label (`Administrator: `), so allow one before the path.
 */
const TITLE_EXE_PREFIX = /^(?:[^\\\r\n]{1,40}:\s*)?[A-Za-z]:\\.*?\.exe(?:\s+-\s+|$)/i

/**
 * Turns a raw OSC title into a tab label, or null when it carries nothing worth showing. The leading icon stays (see `terminalTitleText`
 * for how it is kept still); the exe path is dropped so a plain shell keeps its "pwsh 1".
 */
export function cleanTerminalTitle(raw: string): string | null {
    const title = raw.trim().replace(TITLE_EXE_PREFIX, '').trim()
    return terminalTitleText(title) ? title : null
}

/**
 * A title without its leading spinner icon. Two titles with the same text are the same label: the store keeps the icon it already shows,
 * so a working TUI never animates the tab (and never re-renders the strip) on every spinner frame.
 */
export function terminalTitleText(title: string | null | undefined): string {
    return (title ?? '').replace(TITLE_SPINNER_PREFIX, '').trim()
}

/**
 * Tab label: the user's rename wins, then the title the running program set, otherwise the shell name plus the tab's own number (cmd 1,
 * cmd 2). The number belongs to the tab, not to its slot — dragging a tab around, or closing its neighbour, never renames a live shell.
 */
export function terminalTabLabel(tab: TerminalTab): string {
    const custom = tab.name?.trim()
    return custom || tab.title || `${tab.shellLabel} ${tab.number}`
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

/** A group tab: one entry on the strip holding two or more terminal panes in a split tree. */
export interface TerminalGroup {
    /** Stable id in its own namespace (`g1`, `g2`…), separate from terminal ids (`t1`…). */
    id: string
    /** User-set group name; null = `Group N`. */
    name: string | null
    /** Number bound when the group is created — renames and tab reorders never change it. */
    number: number
    /** Split tree inside the group (always at least two leaves). */
    layout: PaneLayout
    /** Terminal id of the pane the group last focused (always a member of `layout`). */
    activeId: string
}

/** Label shown on a group pill: the user's rename wins, otherwise `Group N`. */
export function groupLabel(group: Pick<TerminalGroup, 'name' | 'number'>): string {
    const custom = group.name?.trim()
    return custom || `Group ${group.number}`
}

/** Number for a new group: one past the highest live group, never derived from the strip order or an array length. */
export function nextGroupNumber(groups: readonly Pick<TerminalGroup, 'number'>[]): number {
    let highest = 0
    for (const group of groups) if (group.number > highest) highest = group.number
    return highest + 1
}

/** The group a terminal belongs to, or null when it is a single tab. */
export function groupOfTerminal(groups: readonly TerminalGroup[], tabId: string): TerminalGroup | null {
    for (const group of groups) if (paneLayoutIds(group.layout).includes(tabId)) return group
    return null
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

/** Splitter ratio bounds — neither pane may shrink below a fifth of its region. */
export const MIN_PANE_RATIO = 0.2
export const MAX_PANE_RATIO = 0.8

export function clampPaneRatio(value: number): number {
    return Math.min(MAX_PANE_RATIO, Math.max(MIN_PANE_RATIO, value))
}

/** Side of a pane a dragged tab points at — the new shell takes that half of the pane. */
export type PaneEdge = 'left' | 'right' | 'top' | 'bottom'

/**
 * How the shells on screen are split: a binary tree of leaves (pane ids) and splits. `dir: 'col'` puts `a` left of `b`, `dir: 'row'`
 * puts `a` above `b`. A drop halves the pane it lands on, so this can nest freely — every edge is placeable, not just a fixed 2×2 grid.
 */
export type PaneLayout =
    | { kind: 'leaf'; id: string }
    | { kind: 'split'; dir: 'col' | 'row'; ratio: number; a: PaneLayout; b: PaneLayout }

/** A leaf's box inside the views, in 0–1 coordinates (a = left/top, b = right/bottom). */
export interface PaneRect {
    id: string
    x: number
    y: number
    w: number
    h: number
}

/** One split's dividing line: its box, direction and where the line sits inside it. */
export interface PaneSplitHandle {
    path: number[]
    dir: 'col' | 'row'
    ratio: number
    x: number
    y: number
    w: number
    h: number
}

const EDGE_PRIORITY: PaneEdge[] = ['right', 'left', 'bottom', 'top']

/** Every pane id of a layout, in reading order (a before b, top before bottom). */
export function paneLayoutIds(layout: PaneLayout | null): string[] {
    if (!layout) return []
    if (layout.kind === 'leaf') return [layout.id]
    return [...paneLayoutIds(layout.a), ...paneLayoutIds(layout.b)]
}

/**
 * The layout after activating `id` (a tab click, Ctrl+Tab, a new shell). A split is kept as it is even when `id` is not part of it — that
 * tab is shown alone (see `visiblePanes`) and the split comes back once one of its shells is active again. Without a split, `id` simply
 * becomes the single pane.
 */
export function activatePaneLayout(layout: PaneLayout | null, id: string): PaneLayout {
    if (layout?.kind === 'split') return layout
    if (layout?.kind === 'leaf' && layout.id === id) return layout
    return { kind: 'leaf', id }
}

/** Shells actually on screen: the split while the active tab is part of it, otherwise the active tab alone, full size. */
export function visiblePanes(paneIds: string[], activeId: string | null): string[] {
    if (!activeId || paneIds.includes(activeId)) return paneIds
    return [activeId]
}

/**
 * Splits `targetId`'s pane on `edge` and puts `newId` in that half — the other half keeps its shell. Null when the target is not on
 * screen or the id is already there.
 */
export function splitPaneAtEdge(layout: PaneLayout | null, targetId: string, edge: PaneEdge, newId: string): PaneLayout | null {
    const ids = paneLayoutIds(layout)
    if (!layout || ids.includes(newId) || !ids.includes(targetId)) return null
    const fresh: PaneLayout = { kind: 'leaf', id: newId }
    let found = false
    const walk = (node: PaneLayout): PaneLayout => {
        if (node.kind === 'split') {
            const a = walk(node.a)
            const b = walk(node.b)
            return a === node.a && b === node.b ? node : { ...node, a, b }
        }
        if (node.id !== targetId) return node
        found = true
        if (edge === 'left') return { kind: 'split', dir: 'col', ratio: 0.5, a: fresh, b: node }
        if (edge === 'right') return { kind: 'split', dir: 'col', ratio: 0.5, a: node, b: fresh }
        if (edge === 'top') return { kind: 'split', dir: 'row', ratio: 0.5, a: fresh, b: node }
        return { kind: 'split', dir: 'row', ratio: 0.5, a: node, b: fresh }
    }
    const next = walk(layout)
    return found ? next : null
}

/** Takes a shell off the split; its sibling takes over the freed space (the tree collapses). Null when it is not there or is the only pane. */
export function removePaneFromLayout(layout: PaneLayout | null, id: string): PaneLayout | null {
    if (!layout || layout.kind === 'leaf') return null
    let removed = false
    const walk = (node: PaneLayout): PaneLayout | null => {
        if (node.kind === 'leaf') {
            if (node.id !== id) return node
            removed = true
            return null
        }
        const a = walk(node.a)
        const b = walk(node.b)
        if (!a) return b
        if (!b) return a
        return a === node.a && b === node.b ? node : { ...node, a, b }
    }
    const next = walk(layout)
    return removed ? next : null
}

/**
 * Moves an already-split shell to `edge` of another pane: it leaves its own leaf (the sibling takes over) and halves the target, so the
 * pane count never changes. Null when either id is missing or the shell would be dropped on itself.
 */
export function movePaneToEdge(layout: PaneLayout | null, id: string, targetId: string, edge: PaneEdge): PaneLayout | null {
    const ids = paneLayoutIds(layout)
    if (!layout || id === targetId || !ids.includes(id) || !ids.includes(targetId)) return null
    const without = removePaneFromLayout(layout, id)
    return without ? splitPaneAtEdge(without, targetId, edge, id) : null
}

/** Swaps two shells between their panes (dragging one pane's name chip onto another). Unknown ids leave the layout alone. */
export function swapLayoutPanes(layout: PaneLayout | null, a: string, b: string): PaneLayout | null {
    if (!layout || a === b || !paneLayoutIds(layout).includes(a) || !paneLayoutIds(layout).includes(b)) return layout
    const walk = (node: PaneLayout): PaneLayout => {
        if (node.kind === 'split') return { ...node, a: walk(node.a), b: walk(node.b) }
        return node.id === a ? { ...node, id: b } : node.id === b ? { ...node, id: a } : node
    }
    return walk(layout)
}

/** Moves one split's dividing line. `path` is the split's address (0 = a, 1 = b, from `splitHandles`). */
export function setLayoutSplitRatio(layout: PaneLayout, path: readonly number[], ratio: number): PaneLayout {
    if (layout.kind === 'leaf') return layout
    if (!path.length) return { ...layout, ratio: clampPaneRatio(ratio) }
    const [step, ...rest] = path
    return step === 0
        ? { ...layout, a: setLayoutSplitRatio(layout.a, rest, ratio) }
        : { ...layout, b: setLayoutSplitRatio(layout.b, rest, ratio) }
}

/** One node's box while walking the tree. */
interface LayoutBox {
    x: number
    y: number
    w: number
    h: number
}

type PaneSplit = Extract<PaneLayout, { kind: 'split' }>

/** Visits every node with its absolute box (0–1). A split also carries the address `setLayoutSplitRatio` takes. */
function walkLayout(
    node: PaneLayout,
    box: LayoutBox,
    path: number[],
    visit: {
        leaf(id: string, box: LayoutBox): void
        split(node: PaneSplit, box: LayoutBox, path: number[]): void
    }
): void {
    if (node.kind === 'leaf') {
        visit.leaf(node.id, box)
        return
    }
    visit.split(node, box, path)
    const ratio = clampPaneRatio(node.ratio)
    const a: LayoutBox =
        node.dir === 'col'
            ? { x: box.x, y: box.y, w: box.w * ratio, h: box.h }
            : { x: box.x, y: box.y, w: box.w, h: box.h * ratio }
    const b: LayoutBox =
        node.dir === 'col'
            ? { x: box.x + box.w * ratio, y: box.y, w: box.w * (1 - ratio), h: box.h }
            : { x: box.x, y: box.y + box.h * ratio, w: box.w, h: box.h * (1 - ratio) }
    walkLayout(node.a, a, [...path, 0], visit)
    walkLayout(node.b, b, [...path, 1], visit)
}

/** Every leaf's box, in reading order. */
export function layoutRects(layout: PaneLayout): PaneRect[] {
    const rects: PaneRect[] = []
    walkLayout(layout, { x: 0, y: 0, w: 1, h: 1 }, [], {
        leaf: (id, box) => rects.push({ id, ...box }),
        split: () => {},
    })
    return rects
}

/** Every split's box and ratio, so the panel can draw one draggable line per split. */
export function splitHandles(layout: PaneLayout): PaneSplitHandle[] {
    const handles: PaneSplitHandle[] = []
    walkLayout(layout, { x: 0, y: 0, w: 1, h: 1 }, [], {
        leaf: () => {},
        split: (node, box, path) => handles.push({ path, dir: node.dir, ratio: clampPaneRatio(node.ratio), ...box }),
    })
    return handles
}

/**
 * The edge of a pane a drag points at, from the pointer's 0–1 position inside it. Right wins an exact tie (the old "add to the right"
 * habit), then left, bottom and top.
 */
export function paneEdgeAt(fx: number, fy: number): PaneEdge {
    const distance: Record<PaneEdge, number> = { left: fx, right: 1 - fx, top: fy, bottom: 1 - fy }
    let best: PaneEdge = 'right'
    let bestDistance = Infinity
    for (const edge of EDGE_PRIORITY) {
        if (distance[edge] < bestDistance - 1e-9) {
            best = edge
            bestDistance = distance[edge]
        }
    }
    return best
}

/** Direction of the pane an Alt+Shift+Arrow press points at. */
export type PaneDirection = 'left' | 'right' | 'up' | 'down'

/**
 * The nearest pane in `direction` (Alt+Shift+arrows). A pane that starts beyond the active pane's edge and overlaps it on the other axis wins
 * first — nearest gap, then topmost / leftmost on a tie. When the active pane spans the whole column or row (a full-height pane on the left
 * with two stacked panes beside it), the nearest pane whose centre sits in that half still moves, so Alt+Shift+↑ / Alt+Shift+↓ keep working. Null when
 * no pane lies that way, so callers can leave the key to the shell.
 */
export function paneInDirection(rects: PaneRect[], activeId: string | null, direction: PaneDirection): string | null {
    const active = rects.find(rect => rect.id === activeId)
    if (!active) return null
    const horizontal = direction === 'left' || direction === 'right'
    let best: PaneRect | null = null
    let bestGap = Infinity
    for (const rect of rects) {
        if (rect.id === active.id) continue
        const gap =
            direction === 'left'
                ? active.x - (rect.x + rect.w)
                : direction === 'right'
                  ? rect.x - (active.x + active.w)
                  : direction === 'up'
                    ? active.y - (rect.y + rect.h)
                    : rect.y - (active.y + active.h)
        if (gap < -1e-9) continue
        const overlap = horizontal
            ? Math.min(rect.y + rect.h, active.y + active.h) - Math.max(rect.y, active.y)
            : Math.min(rect.x + rect.w, active.x + active.w) - Math.max(rect.x, active.x)
        if (overlap <= 1e-9) continue
        const cross = horizontal ? rect.y : rect.x
        const bestCross = best ? (horizontal ? best.y : best.x) : Infinity
        if (gap < bestGap - 1e-9 || (Math.abs(gap - bestGap) <= 1e-9 && cross < bestCross)) {
            best = rect
            bestGap = gap
        }
    }
    if (best) return best.id
    // Smart fallback: a pane diagonally in that half (the tall left pane of a [left | top / bottom] split).
    const activeAxis = horizontal ? active.x + active.w / 2 : active.y + active.h / 2
    const activeCross = horizontal ? active.y + active.h / 2 : active.x + active.w / 2
    const forward = direction === 'right' || direction === 'down'
    let fallback: PaneRect | null = null
    let bestScore = Infinity
    for (const rect of rects) {
        if (rect.id === active.id) continue
        const axis = horizontal ? rect.x + rect.w / 2 : rect.y + rect.h / 2
        const axisDistance = forward ? axis - activeAxis : activeAxis - axis
        if (axisDistance <= 1e-9) continue
        const cross = horizontal ? rect.y + rect.h / 2 : rect.x + rect.w / 2
        const score = axisDistance + Math.abs(cross - activeCross) * 2
        const fallbackCross = fallback ? (horizontal ? fallback.y + fallback.h / 2 : fallback.x + fallback.w / 2) : Infinity
        if (score < bestScore - 1e-9 || (Math.abs(score - bestScore) <= 1e-9 && cross < fallbackCross)) {
            fallback = rect
            bestScore = score
        }
    }
    return fallback?.id ?? null
}

export function paneAbove(rects: PaneRect[], activeId: string | null): string | null {
    return paneInDirection(rects, activeId, 'up')
}

export function paneBelow(rects: PaneRect[], activeId: string | null): string | null {
    return paneInDirection(rects, activeId, 'down')
}

export function paneLeft(rects: PaneRect[], activeId: string | null): string | null {
    return paneInDirection(rects, activeId, 'left')
}

export function paneRight(rects: PaneRect[], activeId: string | null): string | null {
    return paneInDirection(rects, activeId, 'right')
}

/**
 * Which of the panel card's rounded bottom corners a split pane sits in, so its active ring can curve with the card instead of cutting
 * the corner square. The top corners sit under the header.
 */
export function paneRectCorners(rect: PaneRect): { left: boolean; right: boolean } {
    const onBottom = rect.y + rect.h > 1 - 1e-6
    return { left: onBottom && rect.x < 1e-6, right: onBottom && rect.x + rect.w > 1 - 1e-6 }
}
