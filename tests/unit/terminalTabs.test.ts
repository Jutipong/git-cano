import { describe, expect, it } from 'vitest'

import {
    activatePane,
    addPane,
    canAddTerminal,
    clampPaneRatio,
    MAX_TERMINAL_PANES,
    moveTerminalTab,
    nextTerminalNumber,
    nextTerminalTabId,
    paneBottomCorners,
    paneGridArea,
    prevTerminalTabId,
    removePane,
    swapPanes,
    terminalTabLabel,
    verticalPaneId,
    visiblePanes,
    type TerminalTab,
} from '../../src/renderer/src/utils/terminalTabs'

function tab(id: string, shell: TerminalTab['shell'], number: number, name: string | null = null): TerminalTab {
    const shellLabel = shell === 'cmd' ? 'cmd' : shell === 'pwsh' ? 'pwsh' : 'powershell'
    return { id, shell, shellLabel, number, name }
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

describe('addPane', () => {
    it('appends a shell that is not on screen yet', () => {
        expect(addPane(['t1'], 't2')).toEqual(['t1', 't2'])
    })

    it('ignores a shell already shown and a full grid', () => {
        const panes = ['t1', 't2']
        expect(addPane(panes, 't2')).toBe(panes)
        const full = ['t1', 't2', 't3', 't4']
        expect(full).toHaveLength(MAX_TERMINAL_PANES)
        expect(addPane(full, 't5')).toBe(full)
    })
})

describe('removePane', () => {
    it('takes a shell off the grid', () => {
        expect(removePane(['t1', 't2', 't3'], 't2')).toEqual(['t1', 't3'])
    })

    it('keeps the last pane and ignores unknown ids', () => {
        const single = ['t1']
        expect(removePane(single, 't1')).toBe(single)
        const panes = ['t1', 't2']
        expect(removePane(panes, 'gone')).toBe(panes)
    })
})

describe('activatePane', () => {
    it('keeps a split grid, whether or not the tab is part of it', () => {
        const split = ['t1', 't2', 't3']
        expect(activatePane(split, 't2')).toBe(split)
        expect(activatePane(split, 't4')).toBe(split)
    })

    it('makes the tab the single pane when there is no split', () => {
        expect(activatePane(['t1'], 't2')).toEqual(['t2'])
        expect(activatePane([], 't1')).toEqual(['t1'])
        const single = ['t1']
        expect(activatePane(single, 't1')).toBe(single)
    })
})

describe('visiblePanes', () => {
    it('shows the grid while the active tab is part of it', () => {
        const split = ['t1', 't2', 't3']
        expect(visiblePanes(split, 't2')).toBe(split)
        expect(visiblePanes(split, null)).toBe(split)
    })

    it('shows a tab outside the grid alone', () => {
        expect(visiblePanes(['t1', 't2', 't3'], 't4')).toEqual(['t4'])
    })
})

describe('paneGridArea', () => {
    it('fills the single pane, splits two left | right and four as 2x2', () => {
        expect(paneGridArea(0, 1)).toBe('1 / 1 / 2 / 2')
        expect([0, 1].map(i => paneGridArea(i, 2))).toEqual(['1 / 1 / 2 / 2', '1 / 3 / 2 / 4'])
        expect([0, 1, 2, 3].map(i => paneGridArea(i, 4))).toEqual([
            '1 / 1 / 2 / 2',
            '1 / 3 / 2 / 4',
            '3 / 1 / 4 / 2',
            '3 / 3 / 4 / 4',
        ])
    })

    it('stretches the third of three panes across the bottom row', () => {
        expect(paneGridArea(2, 3)).toBe('3 / 1 / 4 / 4')
    })
})

describe('verticalPaneId', () => {
    it('moves between the rows of a 2x2 grid, column by column', () => {
        const grid = ['a', 'b', 'c', 'd']
        expect(verticalPaneId(grid, 'a', 1)).toBe('c')
        expect(verticalPaneId(grid, 'b', 1)).toBe('d')
        expect(verticalPaneId(grid, 'c', -1)).toBe('a')
        expect(verticalPaneId(grid, 'd', -1)).toBe('b')
    })

    it('leads both top panes of three to the spanning bottom one, and back up to the left', () => {
        const grid = ['a', 'b', 'c']
        expect(verticalPaneId(grid, 'a', 1)).toBe('c')
        expect(verticalPaneId(grid, 'b', 1)).toBe('c')
        expect(verticalPaneId(grid, 'c', -1)).toBe('a')
    })

    it('is null at the grid edge, without rows, or for a tab shown alone', () => {
        expect(verticalPaneId(['a', 'b', 'c', 'd'], 'a', -1)).toBeNull()
        expect(verticalPaneId(['a', 'b', 'c', 'd'], 'c', 1)).toBeNull()
        expect(verticalPaneId(['a', 'b'], 'a', 1)).toBeNull()
        expect(verticalPaneId(['a'], 'a', -1)).toBeNull()
        expect(verticalPaneId(['a', 'b', 'c'], 'x', 1)).toBeNull()
        expect(verticalPaneId(['a', 'b', 'c'], null, 1)).toBeNull()
    })
})

describe('paneBottomCorners', () => {
    const corners = (count: number) => Array.from({ length: count }, (_, i) => paneBottomCorners(i, count))

    it('gives each side-by-side pane its own bottom corner', () => {
        expect(corners(2)).toEqual([
            { left: true, right: false },
            { left: false, right: true },
        ])
    })

    it('gives both bottom corners to the full-width third pane and none to the top row', () => {
        expect(corners(3)).toEqual([
            { left: false, right: false },
            { left: false, right: false },
            { left: true, right: true },
        ])
    })

    it('rounds only the bottom row of a 2x2 grid', () => {
        expect(corners(4)).toEqual([
            { left: false, right: false },
            { left: false, right: false },
            { left: true, right: false },
            { left: false, right: true },
        ])
    })
})

describe('swapPanes', () => {
    it('swaps two panes in place', () => {
        expect(swapPanes(['t1', 't2', 't3'], 't1', 't3')).toEqual(['t3', 't2', 't1'])
    })

    it('ignores the same pane and ids that are not on screen', () => {
        const panes = ['t1', 't2']
        expect(swapPanes(panes, 't1', 't1')).toBe(panes)
        expect(swapPanes(panes, 't1', 'gone')).toBe(panes)
    })
})

describe('clampPaneRatio', () => {
    it('keeps every pane at least a fifth of the grid', () => {
        expect(clampPaneRatio(0.05)).toBe(0.2)
        expect(clampPaneRatio(0.5)).toBe(0.5)
        expect(clampPaneRatio(0.95)).toBe(0.8)
    })
})
