import { defineStore } from 'pinia'
import { computed, ref } from 'vue'

import {
    canAddTerminal,
    cleanTerminalTitle,
    groupLabel,
    groupOfTerminal,
    movePaneToEdge,
    moveTerminalTab,
    nextGroupNumber,
    nextTerminalNumber,
    paneLayoutIds,
    removePaneFromLayout,
    setLayoutSplitRatio,
    splitPaneAtEdge,
    swapLayoutPanes,
    terminalTabLabel,
    terminalTitleText,
    type PaneEdge,
    type TerminalGroup,
    type TerminalTab,
} from '../utils/terminalTabs'
import { useUiStore } from './ui'

import type { TerminalShell } from '@shared/types'

/** Terminal tabs of one repo: the shells it owns, its group entries, which entry is on screen, and how the panel sits. */
export interface RepoTerminals {
    /** Every live shell, flat — single entries and group members alike. */
    tabs: TerminalTab[]
    /** Group entries (two or more panes each) shown on the strip alongside the single tabs. */
    groups: TerminalGroup[]
    /** Order of the strip: a single tab id or a group id. */
    entryOrder: string[]
    /** Active entry on the strip: a single tab id or a group id. */
    activeEntryId: string | null
    /** Terminal that has the keyboard — always a member of `activeEntryId` (or the single tab itself). */
    activeId: string | null
    /** Toggled away from the graph toolbar: the shells keep running, the panel is just not painted. */
    hidden: boolean
    /** True while this repo's panel is the teleported full-height overlay instead of the bottom strip. */
    expanded: boolean
}

/** The terminal an entry activates: its own id for a single, the remembered (or first) pane for a group. */
function entryActiveId(entryId: string, tabs: TerminalTab[], groups: TerminalGroup[]): string | null {
    const group = groups.find(item => item.id === entryId)
    if (group) {
        const ids = paneLayoutIds(group.layout)
        return ids.includes(group.activeId) ? group.activeId : (ids[0] ?? null)
    }
    return tabs.some(tab => tab.id === entryId) ? entryId : null
}

export const useTerminalStore = defineStore('terminal', () => {
    /**
     * Terminals per repo path. Memory-only (never persisted): a closed app starts with no terminal anywhere, and shells are killed on
     * repo-tab close, on "kill all" and on app quit. A repo with no entry owns no session and shows no panel — nothing spawns until the
     * user asks for a shell.
     */
    const terminals = ref<Record<string, RepoTerminals>>({})
    /** Monotonic id sources — ids are never reused, so a remounted panel finds its live shell again. */
    let terminalSeq = 0
    let groupSeq = 0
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
     * Adds a single shell tab for a repo (the graph button, Ctrl+T or the panel `+`). Returns its id, or null once the repo is at the
     * cap. It always lands as its own entry — never inside the active group. Only records the tab — the mounted panel spawns the pty for
     * that id.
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
        const tab: TerminalTab = { id, shell, shellLabel, number, name: null, title: null }
        setRepoTerminals(path, {
            tabs: current ? [...current.tabs, tab] : [tab],
            groups: current?.groups ?? [],
            entryOrder: current ? [...current.entryOrder, id] : [id],
            activeEntryId: id,
            activeId: id,
            hidden: false,
            expanded: current?.expanded ?? false,
        })
        return id
    }

    /** Switches the active entry on the strip (a single tab or a group). A group returns to its remembered pane, else the first. */
    function setActiveEntry(path: string, entryId: string) {
        const state = repoTerminals(path)
        if (!state || !state.entryOrder.includes(entryId)) return
        const group = state.groups.find(item => item.id === entryId)
        const nextActive = entryActiveId(entryId, state.tabs, state.groups)
        if (!nextActive) return
        if (state.activeEntryId === entryId && state.activeId === nextActive) return
        const groups =
            group && group.activeId !== nextActive
                ? state.groups.map(item => (item.id === group.id ? { ...item, activeId: nextActive } : item))
                : state.groups
        setRepoTerminals(path, { ...state, groups, activeEntryId: entryId, activeId: nextActive })
    }

    /** Gives a terminal the keyboard, activating whichever entry (single tab or group) owns it. */
    function setActiveTerminal(path: string, terminalId: string) {
        const state = repoTerminals(path)
        if (!state || !state.tabs.some(tab => tab.id === terminalId)) return
        const group = groupOfTerminal(state.groups, terminalId)
        const entryId = group?.id ?? terminalId
        if (state.activeEntryId === entryId && state.activeId === terminalId && (!group || group.activeId === terminalId)) return
        const groups =
            group && group.activeId !== terminalId
                ? state.groups.map(item => (item.id === group.id ? { ...item, activeId: terminalId } : item))
                : state.groups
        setRepoTerminals(path, { ...state, groups, activeEntryId: entryId, activeId: terminalId })
    }

    /**
     * Handles both pane-edge drop gestures: dragging a single tab pill onto a pane edge either creates a new group with the target
     * single tab or joins the active group at the pointed pane, while dragging a pane chip inside a group moves that shell to the
     * pointed edge (pane count unchanged). Group pills never call this — groups are reordered only.
     */
    function dropTerminalPane(path: string, id: string, targetId: string, edge: PaneEdge) {
        const state = repoTerminals(path)
        if (!state || !state.tabs.some(tab => tab.id === id)) return

        const sourceGroup = groupOfTerminal(state.groups, id)
        if (sourceGroup) {
            if (id === targetId) return
            const layout = movePaneToEdge(sourceGroup.layout, id, targetId, edge)
            if (!layout) return
            const groups = state.groups.map(group => (group.id === sourceGroup.id ? { ...group, layout, activeId: id } : group))
            setRepoTerminals(path, { ...state, groups, activeEntryId: sourceGroup.id, activeId: id })
            return
        }

        if (id === targetId) return
        const targetGroup = groupOfTerminal(state.groups, targetId)
        if (targetGroup) {
            const layout = splitPaneAtEdge(targetGroup.layout, targetId, edge, id)
            if (!layout) return
            const groups = state.groups.map(group => (group.id === targetGroup.id ? { ...group, layout, activeId: id } : group))
            const entryOrder = state.entryOrder.filter(entryId => entryId !== id)
            setRepoTerminals(path, { ...state, groups, entryOrder, activeEntryId: targetGroup.id, activeId: id })
            return
        }

        if (!state.entryOrder.includes(targetId) || !state.tabs.some(tab => tab.id === targetId)) return
        const layout = splitPaneAtEdge({ kind: 'leaf', id: targetId }, targetId, edge, id)
        if (!layout) return
        const group: TerminalGroup = {
            id: `g${++groupSeq}`,
            name: null,
            number: nextGroupNumber(state.groups),
            layout,
            activeId: id,
        }
        // The group takes the target tab's slot; the dragged tab's own entry disappears into it.
        const entryOrder = state.entryOrder.map(entryId => (entryId === targetId ? group.id : entryId)).filter(entryId => entryId !== id)
        setRepoTerminals(path, {
            ...state,
            groups: [...state.groups, group],
            entryOrder,
            activeEntryId: group.id,
            activeId: id,
        })
    }

    /**
     * Takes one pane out of its group as a new single tab placed right after the group. The group collapses to a single tab when one
     * member remains; the shell itself keeps running throughout.
     */
    function removeTerminalPane(path: string, terminalId: string) {
        const state = repoTerminals(path)
        if (!state) return
        const group = groupOfTerminal(state.groups, terminalId)
        if (!group) return
        const layout = removePaneFromLayout(group.layout, terminalId)
        if (!layout) return
        const remaining = paneLayoutIds(layout)
        const groupIndex = state.entryOrder.indexOf(group.id)
        if (!remaining.length) return

        if (remaining.length === 1) {
            const remainingId = remaining[0]!
            const entryOrder = [...state.entryOrder]
            if (groupIndex >= 0) entryOrder.splice(groupIndex, 1, remainingId, terminalId)
            else entryOrder.push(remainingId, terminalId)
            const groups = state.groups.filter(item => item.id !== group.id)
            const activeWasGroup = state.activeEntryId === group.id
            setRepoTerminals(path, {
                ...state,
                groups,
                entryOrder,
                activeEntryId: activeWasGroup ? remainingId : state.activeEntryId,
                activeId: activeWasGroup ? remainingId : state.activeId,
            })
            return
        }

        const nextActive = group.activeId !== terminalId && remaining.includes(group.activeId) ? group.activeId : remaining[0]!
        const nextLayout = layout
        const groups = state.groups.map(item => (item.id === group.id ? { ...item, layout: nextLayout, activeId: nextActive } : item))
        const entryOrder = [...state.entryOrder]
        if (groupIndex >= 0) entryOrder.splice(groupIndex + 1, 0, terminalId)
        else entryOrder.push(terminalId)
        const activeWasGroup = state.activeEntryId === group.id
        setRepoTerminals(path, {
            ...state,
            groups,
            entryOrder,
            activeId: activeWasGroup ? nextActive : state.activeId,
        })
    }

    /** "Remove from split all": replaces a group entry with its member tabs in reading order at the same strip position. */
    function dissolveTerminalGroup(path: string, groupId: string) {
        const state = repoTerminals(path)
        const group = state?.groups.find(item => item.id === groupId)
        if (!state || !group) return
        const members = paneLayoutIds(group.layout)
        const index = state.entryOrder.indexOf(groupId)
        if (index < 0 || members.length < 1) return
        const entryOrder = [...state.entryOrder]
        entryOrder.splice(index, 1, ...members)
        const groups = state.groups.filter(item => item.id !== groupId)
        const activeIsMember = !!state.activeId && members.includes(state.activeId)
        const fallbackMember = members[0] ?? null
        const fallbackEntry = state.activeEntryId === groupId && !activeIsMember
        const activeEntryId = activeIsMember ? state.activeId : fallbackEntry ? fallbackMember : state.activeEntryId
        const activeId = fallbackEntry ? fallbackMember : state.activeId
        setRepoTerminals(path, { ...state, groups, entryOrder, activeEntryId, activeId })
    }

    /** Renames a group pill. Blank falls back to `Group N`. */
    function renameTerminalGroup(path: string, groupId: string, name: string) {
        const state = repoTerminals(path)
        if (!state || !state.groups.some(group => group.id === groupId)) return
        const groups = state.groups.map(group => (group.id === groupId ? { ...group, name: name.trim() || null } : group))
        setRepoTerminals(path, { ...state, groups })
    }

    /** Label shown on a strip entry (a group's name / `Group N`, or a single terminal's tab label). */
    function entryLabel(path: string, entryId: string): string {
        const state = repoTerminals(path)
        if (!state) return ''
        const group = state.groups.find(item => item.id === entryId)
        if (group) return groupLabel(group)
        return tabLabel(path, entryId)
    }

    /** Swaps two panes inside the same group (a pane chip dropped on another pane's centre). */
    function swapTerminalPanes(path: string, a: string, b: string) {
        const state = repoTerminals(path)
        if (!state) return
        const group = groupOfTerminal(state.groups, a)
        if (!group || groupOfTerminal(state.groups, b)?.id !== group.id) return
        const layout = swapLayoutPanes(group.layout, a, b)
        if (!layout || layout === group.layout) return
        const groups = state.groups.map(item => (item.id === group.id ? { ...item, layout } : item))
        setRepoTerminals(path, { ...state, groups })
    }

    /** Moves one split's dividing line inside the active group (`path` comes from the panel's split handles). */
    function setSplitRatio(path: string, splitPath: readonly number[], ratio: number) {
        const state = repoTerminals(path)
        if (!state) return
        const group = state.groups.find(item => item.id === state.activeEntryId)
        if (!group) return
        const layout = setLayoutSplitRatio(group.layout, splitPath, ratio)
        const groups = state.groups.map(item => (item.id === group.id ? { ...item, layout } : item))
        setRepoTerminals(path, { ...state, groups })
    }

    /** Renames one shell tab (double-click its pill / chip, Alt+R or Shift+Alt+R). Blank restores the derived label. */
    function renameTerminalTab(path: string, id: string, name: string) {
        const state = repoTerminals(path)
        if (!state) return
        const tabs = state.tabs.map(tab => (tab.id === id ? { ...tab, name: name.trim() || null } : tab))
        setRepoTerminals(path, { ...state, tabs })
    }

    /**
     * Stores the title the shell's program set. It is kept even while a rename hides it, so clearing the rename shows it. A TUI resends its
     * title on every spinner frame; when only the icon changed the update is skipped, so the tab keeps the first icon and never animates.
     */
    function setTerminalTitle(path: string, id: string, rawTitle: string) {
        const state = repoTerminals(path)
        const current = state?.tabs.find(tab => tab.id === id)
        if (!state || !current) return
        const title = cleanTerminalTitle(rawTitle)
        if (terminalTitleText(current.title) === terminalTitleText(title)) return
        const tabs = state.tabs.map(tab => (tab.id === id ? { ...tab, title } : tab))
        setRepoTerminals(path, { ...state, tabs })
    }

    /** Drag-to-reorder the strip entries. The ids (and therefore the live shells) stay with their entry. */
    function reorderEntries(path: string, from: number, to: number) {
        const state = repoTerminals(path)
        if (!state) return
        const entryOrder = moveTerminalTab(state.entryOrder, from, to)
        if (entryOrder === state.entryOrder) return
        setRepoTerminals(path, { ...state, entryOrder })
    }

    /** Label shown for one shell (custom rename, else its own title or "cmd 2"). */
    function tabLabel(path: string, id: string): string {
        const state = repoTerminals(path)
        const index = state?.tabs.findIndex(tab => tab.id === id) ?? -1
        if (!state || index < 0) return ''
        return terminalTabLabel(state.tabs[index])
    }

    /** Kills every shell of a group at once (the pill's ✕ / context menu), disposing each terminal individually. */
    function closeTerminalGroup(path: string, groupId: string) {
        const state = repoTerminals(path)
        const group = state?.groups.find(item => item.id === groupId)
        if (!state || !group) return
        const members = paneLayoutIds(group.layout)
        for (const terminalId of members) void window.api.terminalDispose(terminalId).catch(() => {})
        const memberSet = new Set(members)
        const tabs = state.tabs.filter(tab => !memberSet.has(tab.id))
        if (!tabs.length) {
            setRepoTerminals(path, null)
            return
        }
        const groups = state.groups.filter(item => item.id !== groupId)
        const entryOrder = state.entryOrder.filter(entryId => entryId !== groupId)
        const oldIndex = state.entryOrder.indexOf(groupId)
        let activeEntryId = state.activeEntryId
        let activeId = state.activeId
        if (activeEntryId === groupId) {
            const fallback = entryOrder[Math.min(Math.max(oldIndex, 0), entryOrder.length - 1)] ?? null
            activeEntryId = fallback
            activeId = fallback ? entryActiveId(fallback, tabs, groups) : null
        }
        setRepoTerminals(path, { ...state, tabs, groups, entryOrder, activeEntryId, activeId })
    }

    /**
     * Kills one shell (its pane ✕, Ctrl+W, or the shell exiting on its own). Inside a group only that pane goes; a group left with one
     * member collapses to a single tab. When the last shell goes the repo loses its entry entirely, which unmounts the panel.
     */
    function closeTerminalTab(path: string, id: string) {
        const state = repoTerminals(path)
        if (!state || !state.tabs.some(tab => tab.id === id)) return
        void window.api.terminalDispose(id).catch(() => {})
        const group = groupOfTerminal(state.groups, id)
        if (!group) {
            const tabs = state.tabs.filter(tab => tab.id !== id)
            if (!tabs.length) {
                setRepoTerminals(path, null)
                return
            }
            const oldIndex = state.entryOrder.indexOf(id)
            const entryOrder = state.entryOrder.filter(entryId => entryId !== id)
            if (!entryOrder.length) {
                setRepoTerminals(path, null)
                return
            }
            let activeEntryId = state.activeEntryId
            let activeId = state.activeId
            if (activeEntryId === id) {
                const fallback = entryOrder[Math.min(Math.max(oldIndex, 0), entryOrder.length - 1)] ?? null
                activeEntryId = fallback
                activeId = fallback ? entryActiveId(fallback, tabs, state.groups) : null
            }
            setRepoTerminals(path, { ...state, tabs, entryOrder, activeEntryId, activeId })
            return
        }

        const layout = removePaneFromLayout(group.layout, id)
        if (!layout) return
        const tabs = state.tabs.filter(tab => tab.id !== id)
        const remaining = paneLayoutIds(layout)
        if (remaining.length === 1) {
            const remainingId = remaining[0]!
            const groups = state.groups.filter(item => item.id !== group.id)
            const entryOrder = state.entryOrder.flatMap(entryId => (entryId === group.id ? [remainingId] : [entryId]))
            const activeWasGroup = state.activeEntryId === group.id
            setRepoTerminals(path, {
                ...state,
                tabs,
                groups,
                entryOrder,
                activeEntryId: activeWasGroup ? remainingId : state.activeEntryId,
                activeId: activeWasGroup ? remainingId : state.activeId,
            })
            return
        }

        const nextActive = group.activeId !== id && remaining.includes(group.activeId) ? group.activeId : remaining[0]!
        const groups = state.groups.map(item => (item.id === group.id ? { ...item, layout, activeId: nextActive } : item))
        const activeWasGroup = state.activeEntryId === group.id
        setRepoTerminals(path, {
            ...state,
            tabs,
            groups,
            activeId: activeWasGroup ? nextActive : state.activeId,
        })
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
        setActiveEntry,
        setActiveTerminal,
        dropTerminalPane,
        removeTerminalPane,
        dissolveTerminalGroup,
        renameTerminalGroup,
        entryLabel,
        swapTerminalPanes,
        setSplitRatio,
        renameTerminalTab,
        setTerminalTitle,
        reorderEntries,
        tabLabel,
        closeTerminalGroup,
        closeTerminalTab,
        closeRepoTerminals,
        showTerminals,
        hideTerminals,
        setExpanded,
        isExpanded,
        killAllTerminals,
    }
})

export type { TerminalGroup, TerminalTab }
