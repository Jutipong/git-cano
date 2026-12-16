import { describe, expect, it } from 'vitest'

import {
    activatePaneLayout,
    canAddTerminal,
    clampPaneRatio,
    cleanTerminalTitle,
    groupLabel,
    groupOfTerminal,
    layoutRects,
    MAX_PANE_RATIO,
    MIN_PANE_RATIO,
    movePaneToEdge,
    moveTerminalTab,
    nextGroupNumber,
    nextTerminalNumber,
    nextTerminalTabId,
    paneAbove,
    paneBelow,
    paneEdgeAt,
    paneInDirection,
    paneLayoutIds,
    paneLeft,
    paneRectCorners,
    paneRight,
    prevTerminalTabId,
    removePaneFromLayout,
    setLayoutSplitRatio,
    splitHandles,
    splitPaneAtEdge,
    swapLayoutPanes,
    terminalTabLabel,
    terminalTitleText,
    visiblePanes,
    type PaneLayout,
    type TerminalGroup,
    type TerminalTab,
} from '../../src/renderer/src/utils/terminalTabs'

function tab(id: string, shell: TerminalTab['shell'], number: number, name: string | null = null): TerminalTab {
    const shellLabel = shell === 'cmd' ? 'cmd' : shell === 'pwsh' ? 'pwsh' : 'powershell'
    return { id, shell, shellLabel, number, name }
}

function leaf(id: string): PaneLayout {
    return { kind: 'leaf', id }
}

function group(id: string, number: number, layout: PaneLayout, name: string | null = null): TerminalGroup {
    const first = paneLayoutIds(layout)[0] ?? ''
    return { id, name, number, layout, activeId: first }
}

function split(dir: 'col' | 'row', a: PaneLayout, b: PaneLayout, ratio = 0.5): PaneLayout {
    return { kind: 'split', dir, ratio, a, b }
}

/** a on the left (full height), b over c on the right. */
function threePaneLayout(): PaneLayout {
    return split('col', leaf('a'), split('row', leaf('b'), leaf('c')))
}

/** The classic 2x2, in reading order. */
function fourPaneLayout(): PaneLayout {
    return split('row', split('col', leaf('a'), leaf('b')), split('col', leaf('c'), leaf('d')))
}

describe('terminalTabLabel', () => {
    it("uses the tab's own number, not its slot", () => {
        // The order here is a reordered list: every tab keeps the number it was born with.
        const tabs = [tab('t1', 'cmd', 2), tab('t2', 'powershell', 1), tab('t3', 'cmd', 1)]
        expect(tabs.map(tab => terminalTabLabel(tab))).toEqual(['cmd 2', 'powershell 1', 'cmd 1'])
    })

    it('prefers a custom rename', () => {
        expect(terminalTabLabel(tab('t1', 'cmd', 3, '  build  '))).toBe('build')
    })

    it('falls back to the shell label when the rename is blank', () => {
        expect(terminalTabLabel(tab('t1', 'cmd', 2, '   '))).toBe('cmd 2')
    })

    it("shows the program's title when there is no rename", () => {
        expect(terminalTabLabel({ ...tab('t1', 'pwsh', 1), title: 'Claude Code' })).toBe('Claude Code')
    })

    it("keeps the rename over the program's title, and shows the title once the rename is cleared", () => {
        expect(terminalTabLabel({ ...tab('t1', 'pwsh', 1, 'build'), title: 'Claude Code' })).toBe('build')
        expect(terminalTabLabel({ ...tab('t1', 'pwsh', 1, '  '), title: 'Claude Code' })).toBe('Claude Code')
    })
})

describe('cleanTerminalTitle', () => {
    it('keeps the leading icon', () => {
        expect(cleanTerminalTitle('✳ Claude Code')).toBe('✳ Claude Code')
    })

    it('drops a title that is only an icon', () => {
        expect(cleanTerminalTitle('✳ ')).toBeNull()
    })

    it("treats the shell's own exe-path title as no title", () => {
        expect(cleanTerminalTitle('C:\\Program Files\\PowerShell\\7\\pwsh.exe')).toBeNull()
        expect(cleanTerminalTitle('C:\\WINDOWS\\system32\\cmd.exe')).toBeNull()
    })

    it('drops an elevated shell title that prefixes the exe path', () => {
        expect(
            cleanTerminalTitle('Administrator: C:\\Program Files\\WindowsApps\\Microsoft.PowerShell_7.7.0.0_x64__8wekyb3d8bbwe\\pwsh.exe')
        ).toBeNull()
        expect(cleanTerminalTitle('ผู้ดูแลระบบ: C:\\WINDOWS\\system32\\powershell.exe')).toBeNull()
    })

    it('keeps the command cmd shows after its exe path', () => {
        expect(cleanTerminalTitle('C:\\WINDOWS\\system32\\cmd.exe - claude')).toBe('claude')
    })

    it('keeps the command cmd shows after an elevated exe path', () => {
        expect(cleanTerminalTitle('Administrator: C:\\WINDOWS\\system32\\cmd.exe - claude')).toBe('claude')
    })

    it('keeps ordinary titles, including a leading ~ path', () => {
        expect(cleanTerminalTitle('~/code/git-cano')).toBe('~/code/git-cano')
        expect(cleanTerminalTitle('  vim notes.md ')).toBe('vim notes.md')
        expect(cleanTerminalTitle('   ')).toBeNull()
    })
})

describe('terminalTitleText', () => {
    it('reads every spinner frame as the same text, so the tab keeps one icon', () => {
        const frames = ['✳ Claude Code', '✶ Claude Code', '✻ Claude Code', '· Claude Code', '⠂ Claude Code']
        expect(frames.map(terminalTitleText)).toEqual(frames.map(() => 'Claude Code'))
    })

    it('treats a missing title as empty text', () => {
        expect(terminalTitleText(null)).toBe('')
        expect(terminalTitleText(undefined)).toBe('')
    })
})

describe('groupLabel', () => {
    it('falls back to Group N when unnamed or blank', () => {
        expect(groupLabel({ name: null, number: 1 })).toBe('Group 1')
        expect(groupLabel({ name: '   ', number: 3 })).toBe('Group 3')
    })

    it('prefers a custom rename but keeps the bound number after clearing it', () => {
        expect(groupLabel({ name: '  build  ', number: 2 })).toBe('build')
        expect(groupLabel({ name: 'build', number: 2 })).toBe('build')
        expect(groupLabel({ name: null, number: 2 })).toBe('Group 2')
    })
})

describe('nextGroupNumber', () => {
    it('uses one past the highest live group number', () => {
        expect(nextGroupNumber([])).toBe(1)
        expect(nextGroupNumber([{ number: 1 }, { number: 2 }])).toBe(3)
        expect(nextGroupNumber([{ number: 2 }, { number: 5 }])).toBe(6)
    })

    it('counts the bound number, not the rename text or the group count', () => {
        expect(nextGroupNumber([{ number: 2 }, { number: 4 }])).toBe(5)
        // A group renamed to something that looks like a higher number does not move the counter.
        const renamed = group('g1', 2, split('col', leaf('a'), leaf('b')), 'Group 9')
        expect(nextGroupNumber([renamed])).toBe(3)
    })
})

describe('groupOfTerminal', () => {
    const left = group('g1', 1, split('col', leaf('a'), leaf('b')))
    const right = group('g2', 2, split('row', leaf('c'), leaf('d')))

    it('finds the group a pane belongs to', () => {
        expect(groupOfTerminal([left, right], 'a')?.id).toBe('g1')
        expect(groupOfTerminal([left, right], 'd')?.id).toBe('g2')
    })

    it('returns null for a single tab or an unknown id', () => {
        expect(groupOfTerminal([left, right], 'single')).toBeNull()
        expect(groupOfTerminal([left, right], 'gone')).toBeNull()
        expect(groupOfTerminal([], 'a')).toBeNull()
    })
})

describe('nextTerminalNumber', () => {
    it('numbers per shell, one past the highest live sibling', () => {
        const tabs = [tab('t1', 'cmd', 1), tab('t2', 'pwsh', 1), tab('t3', 'cmd', 3), tab('t4', 'powershell', 2)]
        expect(nextTerminalNumber(tabs, 'cmd')).toBe(4)
        expect(nextTerminalNumber(tabs, 'pwsh')).toBe(2)
        expect(nextTerminalNumber(tabs, 'powershell')).toBe(3)
        expect(nextTerminalNumber([], 'cmd')).toBe(1)
    })
})

describe('canAddTerminal', () => {
    it('stops at the given per-repo cap', () => {
        expect(canAddTerminal(0, 4)).toBe(true)
        expect(canAddTerminal(3, 4)).toBe(true)
        expect(canAddTerminal(4, 4)).toBe(false)
        expect(canAddTerminal(6, 4)).toBe(false)
        expect(canAddTerminal(5, 6)).toBe(true)
        expect(canAddTerminal(6, 6)).toBe(false)
    })
})

describe('nextTerminalTabId', () => {
    const tabs = [{ id: 't1' }, { id: 't2' }, { id: 't3' }]

    it('advances to the next tab and wraps from the last back to the first', () => {
        expect(nextTerminalTabId(tabs, 't1')).toBe('t2')
        expect(nextTerminalTabId(tabs, 't2')).toBe('t3')
        expect(nextTerminalTabId(tabs, 't3')).toBe('t1')
    })

    it('is a no-op with fewer than two tabs, an unknown id or no active tab', () => {
        expect(nextTerminalTabId([], null)).toBeNull()
        expect(nextTerminalTabId([{ id: 't1' }], 't1')).toBeNull()
        expect(nextTerminalTabId(tabs, 'gone')).toBeNull()
        expect(nextTerminalTabId(tabs, null)).toBeNull()
    })
})

describe('prevTerminalTabId', () => {
    const tabs = [{ id: 't1' }, { id: 't2' }, { id: 't3' }]

    it('steps back and wraps from the first to the last', () => {
        expect(prevTerminalTabId(tabs, 't3')).toBe('t2')
        expect(prevTerminalTabId(tabs, 't2')).toBe('t1')
        expect(prevTerminalTabId(tabs, 't1')).toBe('t3')
    })

    it('is a no-op with fewer than two tabs, an unknown id or no active tab', () => {
        expect(prevTerminalTabId([], null)).toBeNull()
        expect(prevTerminalTabId([{ id: 't1' }], 't1')).toBeNull()
        expect(prevTerminalTabId(tabs, 'gone')).toBeNull()
        expect(prevTerminalTabId(tabs, null)).toBeNull()
    })
})

describe('moveTerminalTab', () => {
    const tabs = ['t1', 't2', 't3', 't4']

    it('moves a tab to the target index', () => {
        expect(moveTerminalTab(tabs, 0, 2)).toEqual(['t2', 't3', 't1', 't4'])
        expect(moveTerminalTab(tabs, 3, 0)).toEqual(['t4', 't1', 't2', 't3'])
    })

    it('ignores no-op and out-of-range drags', () => {
        expect(moveTerminalTab(tabs, 1, 1)).toBe(tabs)
        expect(moveTerminalTab(tabs, -1, 2)).toBe(tabs)
        expect(moveTerminalTab(tabs, 0, 9)).toBe(tabs)
    })

    it('never mutates the original list', () => {
        const next = moveTerminalTab(tabs, 0, 3)
        expect(tabs).toEqual(['t1', 't2', 't3', 't4'])
        expect(next).not.toBe(tabs)
    })
})

describe('paneLayoutIds', () => {
    it('walks a split in reading order', () => {
        expect(paneLayoutIds(threePaneLayout())).toEqual(['a', 'b', 'c'])
        expect(paneLayoutIds(fourPaneLayout())).toEqual(['a', 'b', 'c', 'd'])
        expect(paneLayoutIds(null)).toEqual([])
    })
})

describe('activatePaneLayout', () => {
    it('keeps a split as it is, whether or not the tab is part of it', () => {
        const layout = threePaneLayout()
        expect(activatePaneLayout(layout, 'b')).toBe(layout)
        expect(activatePaneLayout(layout, 'z')).toBe(layout)
    })

    it('makes the tab the single pane when there is no split', () => {
        expect(activatePaneLayout(null, 'a')).toEqual(leaf('a'))
        expect(activatePaneLayout(leaf('a'), 'b')).toEqual(leaf('b'))
        const single = leaf('a')
        expect(activatePaneLayout(single, 'a')).toBe(single)
    })
})

describe('splitPaneAtEdge', () => {
    it('halves the pointed pane on each edge', () => {
        expect(splitPaneAtEdge(leaf('a'), 'a', 'right', 'b')).toEqual(split('col', leaf('a'), leaf('b')))
        expect(splitPaneAtEdge(leaf('a'), 'a', 'left', 'b')).toEqual(split('col', leaf('b'), leaf('a')))
        expect(splitPaneAtEdge(leaf('a'), 'a', 'top', 'b')).toEqual(split('row', leaf('b'), leaf('a')))
        expect(splitPaneAtEdge(leaf('a'), 'a', 'bottom', 'b')).toEqual(split('row', leaf('a'), leaf('b')))
    })

    it('splits a pane nested inside the tree without moving the others', () => {
        const next = splitPaneAtEdge(threePaneLayout(), 'b', 'right', 'x')
        expect(next).not.toBeNull()
        expect(paneLayoutIds(next!)).toEqual(['a', 'b', 'x', 'c'])
        expect(layoutRects(next!)).toEqual([
            { id: 'a', x: 0, y: 0, w: 0.5, h: 1 },
            { id: 'b', x: 0.5, y: 0, w: 0.25, h: 0.5 },
            { id: 'x', x: 0.75, y: 0, w: 0.25, h: 0.5 },
            { id: 'c', x: 0.5, y: 0.5, w: 0.5, h: 0.5 },
        ])
    })

    it('refuses an unknown pane and a duplicate', () => {
        expect(splitPaneAtEdge(leaf('a'), 'gone', 'right', 'b')).toBeNull()
        expect(splitPaneAtEdge(leaf('a'), 'a', 'right', 'a')).toBeNull()
    })

    it('has no pane cap — a four-pane split still splits', () => {
        const next = splitPaneAtEdge(fourPaneLayout(), 'a', 'right', 'e')
        expect(paneLayoutIds(next)).toEqual(['a', 'e', 'b', 'c', 'd'])
    })
})

describe('removePaneFromLayout', () => {
    it('collapses the freed space into the sibling', () => {
        expect(removePaneFromLayout(threePaneLayout(), 'a')).toEqual(split('row', leaf('b'), leaf('c')))
        expect(removePaneFromLayout(threePaneLayout(), 'b')).toEqual(split('col', leaf('a'), leaf('c')))
        expect(removePaneFromLayout(threePaneLayout(), 'c')).toEqual(split('col', leaf('a'), leaf('b')))
    })

    it('ignores unknown ids and keeps the last pane', () => {
        const layout = threePaneLayout()
        expect(removePaneFromLayout(layout, 'gone')).toBeNull()
        expect(removePaneFromLayout(leaf('a'), 'a')).toBeNull()
        expect(removePaneFromLayout(null, 'a')).toBeNull()
    })
})

describe('detaching panes until one leaf remains', () => {
    it('collapses to a single leaf when detaches leave one member', () => {
        const layout = threePaneLayout()
        const afterFirst = removePaneFromLayout(layout, 'b')
        expect(afterFirst).not.toBeNull()
        expect(paneLayoutIds(afterFirst!)).toEqual(['a', 'c'])
        const afterSecond = removePaneFromLayout(afterFirst, 'c')
        expect(afterSecond).toEqual(leaf('a'))
        expect(paneLayoutIds(afterSecond!)).toHaveLength(1)

        const twoPane = split('col', leaf('a'), leaf('b'))
        expect(removePaneFromLayout(twoPane, 'b')).toEqual(leaf('a'))
    })
})

describe('movePaneToEdge', () => {
    it('moves an on-screen shell next to another pane without changing the count', () => {
        const next = movePaneToEdge(threePaneLayout(), 'c', 'a', 'right')
        expect(next).not.toBeNull()
        expect(paneLayoutIds(next!)).toEqual(['a', 'c', 'b'])
        expect(layoutRects(next!)).toEqual([
            { id: 'a', x: 0, y: 0, w: 0.25, h: 1 },
            { id: 'c', x: 0.25, y: 0, w: 0.25, h: 1 },
            { id: 'b', x: 0.5, y: 0, w: 0.5, h: 1 },
        ])
    })

    it('leaves the layout alone when the shell is dropped on itself or is unknown', () => {
        expect(movePaneToEdge(threePaneLayout(), 'c', 'c', 'right')).toBeNull()
        expect(movePaneToEdge(threePaneLayout(), 'c', 'gone', 'right')).toBeNull()
        expect(movePaneToEdge(threePaneLayout(), 'gone', 'a', 'right')).toBeNull()
        expect(movePaneToEdge(leaf('a'), 'a', 'a', 'right')).toBeNull()
    })
})

describe('swapLayoutPanes', () => {
    it('swaps two shells between their boxes', () => {
        const next = swapLayoutPanes(threePaneLayout(), 'a', 'c')
        expect(paneLayoutIds(next!)).toEqual(['c', 'b', 'a'])
    })

    it('leaves the layout alone for the same or unknown ids', () => {
        const layout = threePaneLayout()
        expect(swapLayoutPanes(layout, 'a', 'a')).toBe(layout)
        expect(swapLayoutPanes(layout, 'a', 'gone')).toBe(layout)
        expect(swapLayoutPanes(layout, 'gone', 'a')).toBe(layout)
    })
})

describe('setLayoutSplitRatio', () => {
    it('moves the split at the given path', () => {
        const layout = threePaneLayout()
        const next = setLayoutSplitRatio(layout, [1], 0.3)
        expect(next).toEqual(split('col', leaf('a'), split('row', leaf('b'), leaf('c'), 0.3)))
        const root = setLayoutSplitRatio(layout, [], 0.7)
        expect(root).toEqual(split('col', leaf('a'), split('row', leaf('b'), leaf('c')), 0.7))
    })

    it('clamps to the splitter bounds', () => {
        const low = setLayoutSplitRatio(threePaneLayout(), [], 0.05)
        const high = setLayoutSplitRatio(threePaneLayout(), [], 0.95)
        expect(low.kind === 'split' && low.ratio).toBe(MIN_PANE_RATIO)
        expect(high.kind === 'split' && high.ratio).toBe(MAX_PANE_RATIO)
        expect(clampPaneRatio(0.5)).toBe(0.5)
    })
})

describe('layoutRects', () => {
    it('gives every leaf a normalised box in reading order', () => {
        expect(layoutRects(threePaneLayout())).toEqual([
            { id: 'a', x: 0, y: 0, w: 0.5, h: 1 },
            { id: 'b', x: 0.5, y: 0, w: 0.5, h: 0.5 },
            { id: 'c', x: 0.5, y: 0.5, w: 0.5, h: 0.5 },
        ])
        expect(layoutRects(fourPaneLayout())).toEqual([
            { id: 'a', x: 0, y: 0, w: 0.5, h: 0.5 },
            { id: 'b', x: 0.5, y: 0, w: 0.5, h: 0.5 },
            { id: 'c', x: 0, y: 0.5, w: 0.5, h: 0.5 },
            { id: 'd', x: 0.5, y: 0.5, w: 0.5, h: 0.5 },
        ])
    })
})

describe('splitHandles', () => {
    it('lists every split with its box and path', () => {
        expect(splitHandles(threePaneLayout())).toEqual([
            { path: [], dir: 'col', ratio: 0.5, x: 0, y: 0, w: 1, h: 1 },
            { path: [1], dir: 'row', ratio: 0.5, x: 0.5, y: 0, w: 0.5, h: 1 },
        ])
        expect(splitHandles(fourPaneLayout()).map(handle => handle.path)).toEqual([[], [0], [1]])
    })
})

describe('paneEdgeAt', () => {
    it('picks the nearest edge of the pane', () => {
        expect(paneEdgeAt(0.05, 0.5)).toBe('left')
        expect(paneEdgeAt(0.95, 0.5)).toBe('right')
        expect(paneEdgeAt(0.5, 0.05)).toBe('top')
        expect(paneEdgeAt(0.5, 0.95)).toBe('bottom')
        expect(paneEdgeAt(0.4, 0.15)).toBe('top')
    })

    it('gives the right edge an exact centre tie', () => {
        expect(paneEdgeAt(0.5, 0.5)).toBe('right')
    })
})

describe('paneInDirection', () => {
    it('walks the rows of a stacked split', () => {
        const rects = layoutRects(threePaneLayout())
        expect(paneBelow(rects, 'b')).toBe('c')
        expect(paneAbove(rects, 'c')).toBe('b')
        expect(paneAbove(rects, 'b')).toBeNull()
    })

    it('moves left and right between columns, preferring the top pane on a tie', () => {
        const rects = layoutRects(threePaneLayout())
        expect(paneRight(rects, 'a')).toBe('b')
        expect(paneLeft(rects, 'b')).toBe('a')
        expect(paneLeft(rects, 'c')).toBe('a')
        expect(paneLeft(rects, 'a')).toBeNull()
        expect(paneRight(rects, 'b')).toBeNull()
    })

    it('falls back to the nearest pane in that half when the active pane spans the whole column', () => {
        const rects = layoutRects(threePaneLayout())
        expect(paneBelow(rects, 'a')).toBe('c')
        expect(paneAbove(rects, 'a')).toBe('b')
        expect(paneInDirection(rects, 'a', 'right')).toBe('b')
        expect(paneInDirection(rects, 'c', 'up')).toBe('b')
    })

    it('finds the pane underneath in a 2x2 layout', () => {
        const rects = layoutRects(fourPaneLayout())
        expect(paneBelow(rects, 'a')).toBe('c')
        expect(paneBelow(rects, 'b')).toBe('d')
        expect(paneAbove(rects, 'c')).toBe('a')
        expect(paneAbove(rects, 'd')).toBe('b')
        expect(paneBelow(rects, 'c')).toBeNull()
    })

    it('does not move to a pane beside it or when the active tab is unknown', () => {
        const rects = layoutRects(fourPaneLayout())
        expect(paneAbove(rects, 'a')).toBeNull()
        expect(paneLeft(rects, 'a')).toBeNull()
        expect(paneBelow(rects, 'gone')).toBeNull()
        expect(paneAbove([], null)).toBeNull()
    })
})

describe('paneRectCorners', () => {
    it('rounds only the panel card bottom corners', () => {
        expect(paneRectCorners({ id: 'a', x: 0, y: 0, w: 1, h: 1 })).toEqual({ left: true, right: true })
        expect(paneRectCorners({ id: 'a', x: 0, y: 0.5, w: 0.5, h: 0.5 })).toEqual({ left: true, right: false })
        expect(paneRectCorners({ id: 'b', x: 0.5, y: 0.5, w: 0.5, h: 0.5 })).toEqual({ left: false, right: true })
        expect(paneRectCorners({ id: 'c', x: 0, y: 0, w: 1, h: 0.5 })).toEqual({ left: false, right: false })
    })
})

describe('visiblePanes', () => {
    it('shows the split while the active tab is part of it', () => {
        const splitIds = ['t1', 't2', 't3']
        expect(visiblePanes(splitIds, 't2')).toBe(splitIds)
        expect(visiblePanes(splitIds, null)).toBe(splitIds)
    })

    it('shows a tab outside the split alone', () => {
        expect(visiblePanes(['t1', 't2', 't3'], 't4')).toEqual(['t4'])
    })
})
