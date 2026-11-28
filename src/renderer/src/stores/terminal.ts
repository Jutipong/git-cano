import { defineStore } from 'pinia'
import { computed, ref } from 'vue'

import {
    activatePane,
    addPane,
    canAddTerminal,
    clampPaneRatio,
    moveTerminalTab,
    nextTerminalNumber,
    removePane,
    swapPanes,
    terminalTabLabel,
    visiblePanes,
    type TerminalTab,
} from '../utils/terminalTabs'
import { useUiStore } from './ui'

import type { TerminalShell } from '@shared/types'

/** Terminal tabs of one repo: the shells it owns, which one is on screen, and how the panel sits. */
export interface RepoTerminals {
    tabs: TerminalTab[]
    /** The tab that has the keyboard. Outside a split `paneIds` it is shown alone, full size (see `visiblePanes`). */
    activeId: string | null
    /**
     * The split grid, in grid order (1–4, see `paneGridArea`). It is remembered while a tab outside it is active, and comes back once
     * one of its shells is active again. Tabs not listed keep running off screen.
     */
    paneIds: string[]
    /** Splitter positions as the first column's / first row's share of the grid (memory-only, like the rest). */
    colRatio: number
    rowRatio: number
    /** Toggled away from the graph toolbar: the shells keep running, the panel is just not painted. */
    hidden: boolean
    /** True while this repo's panel is the teleported full-height overlay instead of the bottom strip. */
    expanded: boolean
}

export const useTerminalStore = defineStore('terminal', () => {
    /**
     * Terminals per repo path. Memory-only (never persisted): a closed app starts with no terminal anywhere, and shells are killed on
     * repo-tab close, on "kill all" and on app quit. A repo with no entry owns no session and shows no panel — nothing spawns until the
     * user asks for a shell.
     */
    const terminals = ref<Record<string, RepoTerminals>>({})
    /** Monotonic id source — ids are never reused, so a remounted panel finds its live shell again. */
    let terminalSeq = 0
    /** Height (px) of the bottom terminal panel — memory-only UI pref, resets to the default each launch. */
    const terminalHeight = ref(400)

    /** Terminal state of a repo (undefined when it owns no shell). */
    function repoTerminals(path: string): RepoTerminals | undefined {
        return path ? terminals.value[path] : undefined
    }

    /** True when the repo has at least one live shell (its panel stays mounted even while hidden). */
    function terminalExists(path: string): boolean {
        return (repoTerminals(path)?.tabs.length ?? 0) > 0
    }

    /** How many shells a repo holds (for the cap check and the panel header's confirm text). */
    function terminalCount(path: string): number {
        return repoTerminals(path)?.tabs.length ?? 0
    }

    /** Every live shell in the app, across all repos (the panel header's count pill). */
    const totalTerminals = computed(() => Object.values(terminals.value).reduce((sum, state) => sum + state.tabs.length, 0))

    /** True while a repo's panel is on screen (has a shell and isn't toggled away). */
    function panelVisible(path: string): boolean {
        const state = repoTerminals(path)
        return !!state && state.tabs.length > 0 && !state.hidden
    }

    function setRepoTerminals(path: string, state: RepoTerminals | null) {
        if (!path) return
        const next = { ...terminals.value }
        if (state) next[path] = state
        else delete next[path]
        terminals.value = next
    }

    /**
     * Adds a shell tab for a repo (the graph button or the panel `+`). Returns its id, or null once the repo is at the cap. Only records
     * the tab — the mounted panel spawns the pty for that id.
     */
    async function openTerminalTab(path: string): Promise<string | null> {
        const state = repoTerminals(path)
        const ui = useUiStore()
        if (!path || !canAddTerminal(state?.tabs.length ?? 0, ui.terminalMaxTabs)) return null
        const shell: TerminalShell = ui.terminalShell
        const shellLabel = await window.api.terminalShell(shell).catch(() => 'shell')
        // Re-read: if the repo's shells were killed while the label was being resolved, there is no
        // panel left to mount the new tab into, so drop it instead of resurrecting a dead entry.
        const current = repoTerminals(path)
        if (state && !current) return null
        const id = `t${++terminalSeq}`
        const number = nextTerminalNumber(current?.tabs ?? [], shell)
        const tab: TerminalTab = { id, shell, shellLabel, number, name: null }
        // The new shell is activated like a clicked tab: shown alone, while a split grid waits for one of its shells.
        setRepoTerminals(path, {
            tabs: current ? [...current.tabs, tab] : [tab],
            activeId: id,
            paneIds: activatePane(current?.paneIds ?? [], id),
            colRatio: current?.colRatio ?? 0.5,
            rowRatio: current?.rowRatio ?? 0.5,
            hidden: false,
            expanded: current?.expanded ?? false,
        })
        return id
    }

    /**
     * Gives a terminal the keyboard. A tab in the split grid brings the whole grid back; a tab outside it is shown alone, full size, and
     * the grid is kept for later — a click or Ctrl+Tab never changes which shells make up the split.
     */
    function setActiveTerminal(path: string, id: string) {
        const state = repoTerminals(path)
        if (!state || state.activeId === id || !state.tabs.some(tab => tab.id === id)) return
        setRepoTerminals(path, { ...state, activeId: id, paneIds: activatePane(state.paneIds, id) })
    }

    /**
     * Shows a tab dropped on the terminal area next to what is on screen (up to MAX_TERMINAL_PANES) and gives it the keyboard. Dropped
     * while a tab outside the split is shown alone, it starts a new split with that tab, replacing the remembered one.
     */
    function addTerminalPane(path: string, id: string) {
        const state = repoTerminals(path)
        if (!state || !state.tabs.some(tab => tab.id === id)) return
        const onScreen = visiblePanes(state.paneIds, state.activeId)
        const paneIds = addPane(onScreen, id)
        if (paneIds === onScreen) return
        setRepoTerminals(path, { ...state, paneIds, activeId: id })
    }

    /** Takes a shell off the grid — it keeps running as a plain tab. The last pane cannot be removed. */
    function removeTerminalPane(path: string, id: string) {
        const state = repoTerminals(path)
        if (!state) return
        const paneIds = removePane(state.paneIds, id)
        if (paneIds === state.paneIds) return
        const activeId = state.activeId === id ? paneIds[0] : state.activeId
        setRepoTerminals(path, { ...state, paneIds, activeId })
    }

    /** Swaps two panes' places in the grid (a pane's name chip dropped on another pane). */
    function swapTerminalPanes(path: string, a: string, b: string) {
        const state = repoTerminals(path)
        if (!state) return
        const paneIds = swapPanes(state.paneIds, a, b)
        if (paneIds === state.paneIds) return
        setRepoTerminals(path, { ...state, paneIds })
    }

    /** Moves the column or row splitter of a repo's grid. */
    function setPaneRatio(path: string, axis: 'col' | 'row', ratio: number) {
        const state = repoTerminals(path)
        if (!state) return
        const value = clampPaneRatio(ratio)
        setRepoTerminals(path, axis === 'col' ? { ...state, colRatio: value } : { ...state, rowRatio: value })
    }

    /** Renames one tab (double-click on its label). Blank input falls back to the derived label. */
    function renameTerminalTab(path: string, id: string, name: string) {
        const state = repoTerminals(path)
        if (!state) return
        const tabs = state.tabs.map(tab => (tab.id === id ? { ...tab, name: name.trim() || null } : tab))
        setRepoTerminals(path, { ...state, tabs })
    }

    /** Drag-to-reorder inside one repo. The ids (and therefore the live shells) stay with their tab. */
    function reorderTerminals(path: string, from: number, to: number) {
        const state = repoTerminals(path)
        if (!state) return
        setRepoTerminals(path, { ...state, tabs: moveTerminalTab(state.tabs, from, to) })
    }

    /** Label shown on a terminal tab (custom rename, else its own "cmd 2"). */
    function tabLabel(path: string, id: string): string {
        const state = repoTerminals(path)
        const index = state?.tabs.findIndex(tab => tab.id === id) ?? -1
        if (!state || index < 0) return ''
        return terminalTabLabel(state.tabs[index])
    }

    /**
     * Kills one shell (its tab ✕, or the shell exiting on its own). When the last one goes the repo loses its entry entirely, which
     * unmounts the panel.
     */
    function closeTerminalTab(path: string, id: string) {
        const state = repoTerminals(path)
        const index = state?.tabs.findIndex(tab => tab.id === id) ?? -1
        if (!state || index < 0) return
        void window.api.terminalDispose(id).catch(() => {})
        const tabs = state.tabs.filter(tab => tab.id !== id)
        if (!tabs.length) {
            setRepoTerminals(path, null)
            return
        }
        // A closed pane leaves the grid; an emptied grid shows the tab that slid into this one's place, else the one before it.
        let paneIds = state.paneIds.filter(paneId => paneId !== id)
        if (!paneIds.length) paneIds = [tabs[Math.min(index, tabs.length - 1)].id]
        // Hand focus to a pane of the grid — closing a tab that was shown alone brings the remembered split back.
        const activeId = state.activeId === id ? paneIds[0] : state.activeId
        // A grid that shrank below a split while another tab was shown alone has nothing left to remember.
        if (activeId && paneIds.length < 2 && !paneIds.includes(activeId)) paneIds = [activeId]
        setRepoTerminals(path, { ...state, tabs, activeId, paneIds })
    }

    /**
     * Kills every shell of a repo — its panel ✕, and closing the repo tab itself. Shells of OTHER repos are untouched, which is what keeps
     * a workspace switch (it closes git instances of the repos it leaves) from killing shells the user still wants.
     */
    async function closeRepoTerminals(path: string): Promise<void> {
        if (!terminalExists(path)) return
        await window.api.terminalDisposeRepo(path).catch(() => {})
        setRepoTerminals(path, null)
    }

    /** Show the panel again without touching the shells. */
    function showTerminals(path: string) {
        const state = repoTerminals(path)
        if (!state || !state.hidden) return
        setRepoTerminals(path, { ...state, hidden: false })
    }

    /**
     * Hide the panel — the shells keep running (and keep their scrollback) until a ✕ kills them. Hiding is not resizing: the full-height
     * state survives every hide gesture (the header chevron, Ctrl+` from inside the panel, the palette, the graph toolbar), so showing the
     * panel again puts it back exactly as it was. The header's minimize button is the only way out of full mode.
     */
    function hideTerminals(path: string) {
        const state = repoTerminals(path)
        if (!state || state.hidden) return
        setRepoTerminals(path, { ...state, hidden: true })
    }

    /** Expands the panel to the full-height overlay or back to the bottom strip. */
    function setExpanded(path: string, expanded: boolean) {
        const state = repoTerminals(path)
        if (!state || !panelVisible(path)) return
        setRepoTerminals(path, { ...state, expanded })
    }

    /** True when this repo's panel is the teleported overlay (only the active one ever is). */
    function isExpanded(path: string): boolean {
        const state = repoTerminals(path)
        return !!state && state.expanded && !state.hidden
    }

    /** Kills every shell of every repo — the header button, the palette command and its shortcut. */
    async function killAllTerminals(): Promise<number> {
        const total = totalTerminals.value
        await window.api.terminalDisposeAll().catch(() => 0)
        terminals.value = {}
        return total
    }

    /** Current per-repo cap (Settings → Terminal → Tabs) — the panel `+` and its title share this one source. */
    const maxPerRepo = computed(() => useUiStore().terminalMaxTabs)

    return {
        terminals,
        terminalHeight,
        maxPerRepo,
        repoTerminals,
        terminalExists,
        terminalCount,
        totalTerminals,
        panelVisible,
        openTerminalTab,
        setActiveTerminal,
        addTerminalPane,
        removeTerminalPane,
        swapTerminalPanes,
        setPaneRatio,
        renameTerminalTab,
        reorderTerminals,
        tabLabel,
        closeTerminalTab,
        closeRepoTerminals,
        showTerminals,
        hideTerminals,
        setExpanded,
        isExpanded,
        killAllTerminals,
    }
})

export type { TerminalTab }
