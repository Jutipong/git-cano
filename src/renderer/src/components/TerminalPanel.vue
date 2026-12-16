<script setup lang="ts">
    import { computed, nextTick, ref, watch } from 'vue'
    import ILucideChevronDown from '~icons/lucide/chevron-down'
    import ILucideColumns2 from '~icons/lucide/columns2'
    import ILucideMaximize from '~icons/lucide/maximize'
    import ILucideMinimize from '~icons/lucide/minimize'
    import ILucideMinimize2 from '~icons/lucide/minimize-2'
    import ILucidePlus from '~icons/lucide/plus'

    import { useRepoStore } from '../stores/repo'
    import { useTerminalStore } from '../stores/terminal'
    import { useUiStore, TERMINAL_FONT_SIZE_OPTIONS } from '../stores/ui'
    import { isWindows } from '../utils/shortcuts'
    import { useTabDragReorder } from '../utils/tabDrag'
    import { useTabSlider } from '../utils/tabSlider'
    import {
        MAX_PANE_RATIO,
        MIN_PANE_RATIO,
        layoutRects,
        paneEdgeAt,
        paneLayoutIds,
        paneRectCorners,
        splitHandles,
        type PaneEdge,
        type PaneSplitHandle,
    } from '../utils/terminalTabs'
    import BranchChip from './BranchChip.vue'
    import CloseXIcon from './CloseXIcon.vue'
    import TerminalTabContextMenu, { type TerminalMenuState, type TerminalMenuTarget } from './TerminalTabContextMenu.vue'
    import TerminalView from './TerminalView.vue'

    const props = defineProps<{
        /** Repo path whose shells this panel shows — pinned so a mid-flight tab switch can't retarget it. */
        repoPath: string
        /** True while the panel fills the app as an overlay below the repo tab bar (graph hidden). */
        expanded: boolean
        /** True while this repo's tab is active AND the panel isn't toggled away (other panels stay mounted). */
        visible: boolean
    }>()

    const emit = defineEmits<{
        (e: 'close'): void
        (e: 'add-tab'): void
        (e: 'close-tab', id: string): void
        (e: 'close-group', groupId: string): void
        (e: 'exit', id: string): void
        (e: 'toggle-expand'): void
        (e: 'hide'): void
    }>()

    const terminalStore = useTerminalStore()
    const repoStore = useRepoStore()
    const ui = useUiStore()

    const state = computed(() => terminalStore.repoTerminals(props.repoPath))
    const tabs = computed(() => state.value?.tabs ?? [])
    const groups = computed(() => state.value?.groups ?? [])
    const entryOrder = computed(() => state.value?.entryOrder ?? [])
    const activeEntryId = computed(() => state.value?.activeEntryId ?? null)
    const activeId = computed(() => state.value?.activeId ?? null)
    const atCap = computed(() => tabs.value.length >= terminalStore.maxPerRepo)

    /** The active entry's group (null while a single tab is active). */
    const activeGroup = computed(() => groups.value.find(group => group.id === activeEntryId.value) ?? null)
    /** The active entry's split tree — only a group has one; a single tab is shown alone. */
    const layout = computed(() => activeGroup.value?.layout ?? null)
    const layoutIds = computed(() => paneLayoutIds(layout.value))
    /** Shells on screen, in reading order: every leaf of the active group, or the active single tab alone. */
    const paneIds = computed(() => {
        if (activeGroup.value) return layoutIds.value
        const entryId = activeEntryId.value
        return entryId && tabs.value.some(tab => tab.id === entryId) ? [entryId] : []
    })
    const isSplit = computed(() => paneIds.value.length > 1)
    const rects = computed(() => (isSplit.value && layout.value ? layoutRects(layout.value) : []))
    const rectOf = computed(() => new Map(rects.value.map(rect => [rect.id, rect])))
    const handles = computed(() => (isSplit.value && layout.value ? splitHandles(layout.value) : []))

    /** Strip pills in order — one per entry (single tab or group), with its rendered label. */
    const entryItems = computed(() =>
        entryOrder.value.map(id => ({
            id,
            isGroup: groups.value.some(group => group.id === id),
            label: terminalStore.entryLabel(props.repoPath, id),
        }))
    )

    /**
     * The branch this panel's repo is on. Read from the repo tab list, not the active-repo global — panels stay mounted for repos that are
     * not on screen, and each must keep showing its own branch.
     */
    const currentBranch = computed(() => repoStore.tabs.find(tab => tab.path === props.repoPath)?.status.branch ?? '')
    /** Same session color the repo tab and the sidebar's current-branch dot use. */
    const branchColor = computed(() => ui.repoTabColors[props.repoPath] ?? null)

    // Sliding active-entry ring, like the repo tabs, in this repo's tab color.
    const tabStrip = ref<HTMLElement | null>(null)
    const { sliderVisible, sliderClass, sliderStyle } = useTabSlider(
        tabStrip,
        '.terminal-tab',
        () => `${activeEntryId.value}\n${entryOrder.value.join('\n')}`,
        () => branchColor.value ?? 'var(--teal)'
    )

    /** Header A− / A+ step through TERMINAL_FONT_SIZE_OPTIONS; disable whichever end is exhausted. */
    const fontStep = computed(() => {
        const idx = TERMINAL_FONT_SIZE_OPTIONS.indexOf(ui.terminalFontSize)
        return {
            shrink: idx <= 0,
            grow: idx < 0 || idx >= TERMINAL_FONT_SIZE_OPTIONS.length - 1,
            title: `Terminal text — ${ui.terminalFontSize}px`,
        }
    })

    /** The header ✕ mirrors Alt+F4 on Windows — the panel's own keyboard close gesture. */
    const closePanelTitle = computed(() => {
        const base = tabs.value.length > 1 ? `Close all ${tabs.value.length} terminals` : 'Close terminal'
        return isWindows ? `${base} (Alt+F4)` : base
    })

    function tabLabel(id: string): string {
        return terminalStore.tabLabel(props.repoPath, id)
    }

    function entryLabel(id: string): string {
        return terminalStore.entryLabel(props.repoPath, id)
    }

    /** The active shell's keyboard target — a group's remembered pane or the single tab itself. */
    const views = ref<Record<string, { focus: () => void } | null>>({})
    function focusActive() {
        const id = activeId.value
        if (id) views.value[id]?.focus()
    }

    /** Clicking an entry shows its pane(s) and hands the keyboard to its active shell. */
    function activateEntry(entryId: string) {
        terminalStore.setActiveEntry(props.repoPath, entryId)
        void nextTick(() => focusActive())
    }

    /**
     * The whole pill is the click target, like the repo tabs — the label is a plain span and the ✕ stops its own clicks, so a press
     * anywhere on the pill switches entries instead of only landing on the text. Guarded while THIS entry is being renamed: `activate`
     * below would pull the caret back out of the inline rename input.
     */
    function onEntryClick(entryId: string) {
        if (renamingEntryId.value === entryId) return
        activateEntry(entryId)
    }

    /** Arrow keys move between pills without stealing the keyboard from the strip into the shell. */
    let keyboardTabNav = false
    function onEntryKeydown(event: KeyboardEvent, entryId: string) {
        if (renamingEntryId.value === entryId) return
        const list = entryOrder.value
        const index = list.indexOf(entryId)
        if (index < 0) return
        let next = index
        if (event.key === 'ArrowLeft') next = (index - 1 + list.length) % list.length
        else if (event.key === 'ArrowRight') next = (index + 1) % list.length
        else if (event.key === 'Home') next = 0
        else if (event.key === 'End') next = list.length - 1
        else if (event.key === 'Enter' || event.key === ' ') {
            event.preventDefault()
            activateEntry(entryId)
            return
        } else return
        event.preventDefault()
        keyboardTabNav = true
        const nextId = list[next]!
        terminalStore.setActiveEntry(props.repoPath, nextId)
        void nextTick(() => tabEls.value[nextId]?.focus())
    }

    /** Double-click anywhere on the pill starts an entry rename (the group name for a group). */
    function onEntryDblClick(entryId: string) {
        if (renamingEntryId.value === entryId) return
        startEntryRename(entryId)
    }

    function onEntryClose(entryId: string) {
        const item = entryItems.value.find(entry => entry.id === entryId)
        if (!item) return
        if (item.isGroup) emit('close-group', entryId)
        else emit('close-tab', entryId)
    }

    /** Entry pills by id — the strip scrolls once the pills overflow it, so the active one has to follow. */
    const tabEls = ref<Record<string, HTMLElement | null>>({})

    // The active shell can change without a click (closing a pane hands over to a neighbour,
    // Ctrl+Tab cycles entries) — keep the keyboard on whatever is on screen.
    watch(activeId, id => {
        if (!id) return
        const keepOnStrip = keyboardTabNav
        keyboardTabNav = false
        void nextTick(() => {
            if (!keepOnStrip) views.value[id]?.focus()
        })
    })

    // The active entry follows the strip; scroll its pill into view whenever the entry changes.
    watch(activeEntryId, id => {
        if (!id) return
        void nextTick(() => tabEls.value[id]?.scrollIntoView({ block: 'nearest', inline: 'nearest' }))
    })

    /**
     * A press anywhere on the panel that is not a control hands the keyboard back to a shell. The header's empty space, the branch
     * chip, the strip's background and the pane bars used to drop focus to `<body>`, so the teal `:focus-within` edge and the
     * shortcuts it scopes in `App.vue` (Ctrl+W, Alt+Enter, Ctrl+Tab, Alt+F4) read as "outside" after a press that plainly landed in
     * the panel. Left alone: xterm's own screen (it handles the press, from text selection to TUI mouse reporting), controls (a press
     * there must keep its own focus, or Tab through the header would jump into a shell), a pane splitter (it owns the arrow keys) and a
     * draggable chip (`preventDefault` would swallow its dragstart). `preventDefault()` here stops the browser's default press action
     * from moving focus to `<body>` right after the `focus()` call. In a split, the pane under the pointer wins; otherwise the active
     * shell takes the keyboard.
     */
    function onPanelMouseDown(event: MouseEvent) {
        if (event.button !== 0) return
        const target = event.target
        if (!(target instanceof Element)) return
        if (target.closest('.xterm, button, input, textarea, select, a[href], [role="separator"], [role="tab"], [draggable="true"]')) return
        event.preventDefault()
        const paneId = target.closest('.terminal-pane')?.getAttribute('data-pane-id') ?? activeId.value
        if (paneId) views.value[paneId]?.focus()
    }

    /** Double-click an entry pill (or Alt+R) to rename it; Enter/blur confirms, Esc restores. */
    const renamingEntryId = ref<string | null>(null)
    const entryRenameValue = ref('')
    // A ref inside v-for is collected as an array (ref_for), so the input is addressed per entry id —
    // same keyed function-ref pattern as `views` below.
    const entryRenameInputs = ref<Record<string, HTMLInputElement | null>>({})

    function startEntryRename(entryId: string) {
        if (!entryOrder.value.includes(entryId)) return
        renamingEntryId.value = entryId
        entryRenameValue.value = entryLabel(entryId)
        void nextTick(() => {
            const input = entryRenameInputs.value[entryId]
            input?.focus()
            input?.select()
        })
    }

    function commitEntryRename() {
        const entryId = renamingEntryId.value
        if (!entryId) return
        // An untouched field must not pin the program's title (or "cmd 1" / "Group 1") as a fixed name.
        if (entryRenameValue.value.trim() !== entryLabel(entryId)) {
            if (groups.value.some(group => group.id === entryId)) {
                terminalStore.renameTerminalGroup(props.repoPath, entryId, entryRenameValue.value)
            } else {
                terminalStore.renameTerminalTab(props.repoPath, entryId, entryRenameValue.value)
            }
        }
        cancelEntryRename()
    }

    function cancelEntryRename() {
        renamingEntryId.value = null
        entryRenameValue.value = ''
    }

    // Enter / Esc hand the keyboard back to the shell — otherwise the input unmounts and focus drops to <body>.
    // Blur keeps plain commitEntryRename: the user clicked somewhere else on purpose.
    function onEntryRenameEnter() {
        commitEntryRename()
        focusActive()
    }

    function onEntryRenameEscape() {
        cancelEntryRename()
        focusActive()
    }

    /** Alt+R (App.vue) — the keyboard twin of double-clicking the active entry pill. */
    function renameActive() {
        const id = activeEntryId.value
        if (!id || renamingEntryId.value === id) return
        startEntryRename(id)
    }

    /** Double-click a pane chip (or Shift+Alt+R) to rename the terminal in that pane. */
    const renamingPaneId = ref<string | null>(null)
    const paneRenameValue = ref('')
    const paneRenameInputs = ref<Record<string, HTMLInputElement | null>>({})

    function startPaneRename(terminalId: string) {
        if (!tabs.value.some(tab => tab.id === terminalId)) return
        renamingPaneId.value = terminalId
        paneRenameValue.value = tabLabel(terminalId)
        void nextTick(() => {
            const input = paneRenameInputs.value[terminalId]
            input?.focus()
            input?.select()
        })
    }

    function commitPaneRename() {
        const terminalId = renamingPaneId.value
        if (!terminalId) return
        // Untouched field = do not pin the derived shell/title label as a fixed name.
        if (paneRenameValue.value.trim() !== tabLabel(terminalId)) {
            terminalStore.renameTerminalTab(props.repoPath, terminalId, paneRenameValue.value)
        }
        cancelPaneRename()
    }

    function cancelPaneRename() {
        renamingPaneId.value = null
        paneRenameValue.value = ''
    }

    function onPaneRenameEnter() {
        commitPaneRename()
        focusActive()
    }

    function onPaneRenameEscape() {
        cancelPaneRename()
        focusActive()
    }

    /** Shift+Alt+R (App.vue) — rename the terminal in the active pane; a single entry falls back to its tab rename. */
    function renameActivePane() {
        if (!activeGroup.value) {
            renameActive()
            return
        }
        const id = activeId.value
        if (!id || renamingPaneId.value === id) return
        startPaneRename(id)
    }

    function onShellTitle(id: string, title: string) {
        terminalStore.setTerminalTitle(props.repoPath, id, title)
    }

    /** Drag entries like the repo tabs — the id (and its live shell/group) travels with the entry. */
    const {
        draggingKey: draggingEntryId,
        onDragStart,
        onStripDragOver,
        onStripDragLeave,
        onStripDrop,
        endDrag,
    } = useTabDragReorder({
        strip: tabStrip,
        tabSelector: '.terminal-tab',
        keys: () => entryOrder.value,
        reorder: (from, to) => terminalStore.reorderEntries(props.repoPath, from, to),
        canReorder: () => !renamingEntryId.value,
    })

    /**
     * Hand the keyboard back to the active shell after a gesture that moved the layout out from under it. Two cases need it: a drag
     * always ends outside any shell — the press landed on a pill/chip (a non-focusable span), so the browser moved focus to `<body>` —
     * and "Remove from split" unmounts its own button. The `activeId` watcher cannot be relied on either: it only fires when the active
     * shell *changes*, while a reorder, a pane move of the active shell and a swap keep the same id. `nextTick` runs after the store's
     * new layout and the DOM update (a drag's `dragend` fires after its `drop`), so the active shell — the moved one, after
     * `dropTerminalPane` — takes the keyboard.
     */
    function focusActiveAfterLayout() {
        void nextTick(() => focusActive())
    }

    function onDragEnd() {
        endDrag()
        dropHint.value = null
        dropTarget.value = null
        focusActiveAfterLayout()
    }

    /** The single tab being dragged (null for a group pill, which only reorders on the strip). */
    const draggingTabId = computed(() => {
        const id = draggingEntryId.value
        return id && tabs.value.some(tab => tab.id === id) ? id : null
    })
    /** The group pill being dragged — blocked on pane edges (groups never merge). */
    const draggingGroupId = computed(() => {
        const id = draggingEntryId.value
        return id && groups.value.some(group => group.id === id) ? id : null
    })

    /** Dropping a tab on a shell edge merges/creates the group; a group pill or the on-screen tab is blocked. */
    const dropHint = ref<{ ok: boolean; text: string } | null>(null)
    /** The pane and edge the pointer points at while an entry/pane is dragged — the striped half shows where it will go. */
    const dropTarget = ref<{ id: string; edge: PaneEdge } | null>(null)
    /** The shell being dragged by its pane chip (the swap/move gesture), and the pane it would swap with. */
    const draggingPaneId = ref<string | null>(null)
    const paneDropTarget = ref<string | null>(null)

    function checkDrop(target: { id: string; edge: PaneEdge } | null): { ok: boolean; text: string } | null {
        const entryId = draggingEntryId.value
        if (!entryId || !target) return null
        if (draggingGroupId.value) return { ok: false, text: 'Groups can’t be merged — dissolve the group first' }
        const tabId = draggingTabId.value
        if (!tabId) return null
        if (activeEntryId.value === tabId) return { ok: false, text: 'Already on screen — switch to another tab first' }
        return { ok: true, text: `Drop to split · ${paneIds.value.length + 1} panes` }
    }

    /** Panes on screen after the drop: a move keeps the count, a single tab adds one (creating or joining a group). */
    const dropCount = computed(() => {
        if (draggingPaneId.value) return paneIds.value.length
        return paneIds.value.length + 1
    })

    /** Label on the ghost's new half — whichever shell is being dragged. */
    const dropLabel = computed(() => {
        const id = draggingTabId.value ?? draggingPaneId.value
        return id ? tabLabel(id) : ''
    })

    /** The pane-chip drag of a shell already on screen: a move (MOVED) instead of a new pane (NEW). */
    const movingPaneId = computed(() => (draggingPaneId.value && paneIds.value.includes(draggingPaneId.value) ? draggingPaneId.value : null))

    /** The pane to preview: any chip edge target, or a tab target the drop is allowed on. */
    const ghostTarget = computed(() => {
        if (!dropTarget.value) return null
        return draggingPaneId.value || dropHint.value?.ok ? dropTarget.value : null
    })

    const EDGE_LABELS: Record<PaneEdge, string> = { left: 'left', right: 'right', top: 'top', bottom: 'bottom' }

    /** The visible pane under the pointer, else the nearest one (the pointer can sit on a 6px splitter or in an outer gap). */
    function paneAt(clientX: number, clientY: number): HTMLElement | null {
        const panes = viewsEl.value?.querySelectorAll<HTMLElement>('.terminal-pane') ?? []
        let best: HTMLElement | null = null
        let bestDistance = Infinity
        for (const pane of panes) {
            const box = pane.getBoundingClientRect()
            if (box.width === 0 || box.height === 0) continue
            const dx = clientX < box.left ? box.left - clientX : clientX > box.right ? clientX - box.right : 0
            const dy = clientY < box.top ? box.top - clientY : clientY > box.bottom ? clientY - box.bottom : 0
            const distance = dx * dx + dy * dy
            if (distance < bestDistance) {
                best = pane
                bestDistance = distance
            }
        }
        return best
    }

    /** The middle of a pane: dropping a pane chip there swaps the two, while its edges move the shell. */
    const PANE_SWAP_ZONE = 0.3

    function isPaneSwapZone(fx: number, fy: number): boolean {
        return fx > PANE_SWAP_ZONE && fx < 1 - PANE_SWAP_ZONE && fy > PANE_SWAP_ZONE && fy < 1 - PANE_SWAP_ZONE
    }

    /**
     * The target under the pointer, for either drag gesture: an entry tab splits/joins at the nearest edge, while a pane chip uses the
     * same edges to move inside its group and the middle of another pane to swap.
     */
    function updateDropTarget(event: DragEvent) {
        const chipId = draggingPaneId.value
        if (!draggingEntryId.value && !chipId) {
            dropTarget.value = null
            paneDropTarget.value = null
            return
        }
        const pane = paneAt(event.clientX, event.clientY)
        const id = pane?.dataset.paneId
        if (!pane || !id) {
            dropTarget.value = null
            paneDropTarget.value = null
            return
        }
        const box = pane.getBoundingClientRect()
        const fx = (event.clientX - box.left) / box.width
        const fy = (event.clientY - box.top) / box.height
        if (chipId) {
            // Dropping a pane on itself is a no-op either way.
            const onSelf = id === chipId
            const swap = !onSelf && isPaneSwapZone(fx, fy)
            paneDropTarget.value = swap ? id : null
            dropTarget.value = onSelf || swap ? null : { id, edge: paneEdgeAt(fx, fy) }
            return
        }
        paneDropTarget.value = null
        dropTarget.value = { id, edge: paneEdgeAt(fx, fy) }
    }

    function onViewsDragOver(event: DragEvent) {
        if (draggingPaneId.value) {
            updateDropTarget(event)
            if (!paneDropTarget.value && !dropTarget.value) return
            event.preventDefault()
            if (event.dataTransfer) event.dataTransfer.dropEffect = 'move'
            return
        }
        if (!draggingEntryId.value) {
            dropHint.value = null
            dropTarget.value = null
            return
        }
        updateDropTarget(event)
        const check = checkDrop(dropTarget.value)
        dropHint.value = check
        if (!check?.ok) return
        event.preventDefault()
        if (event.dataTransfer) event.dataTransfer.dropEffect = 'move'
    }

    function onViewsDragLeave(event: DragEvent) {
        // dragleave also fires when the pointer crosses into a child (a pane, the xterm) — only a real exit clears the hint.
        const views = event.currentTarget as HTMLElement
        if (views.contains(event.relatedTarget as Node | null)) return
        dropHint.value = null
        dropTarget.value = null
        paneDropTarget.value = null
    }

    function onViewsDrop(event: DragEvent) {
        const chipId = draggingPaneId.value
        if (chipId) {
            event.preventDefault()
            updateDropTarget(event)
            const swapWith = paneDropTarget.value
            const target = dropTarget.value
            onPaneChipDragEnd()
            if (swapWith) terminalStore.swapTerminalPanes(props.repoPath, chipId, swapWith)
            else if (target) terminalStore.dropTerminalPane(props.repoPath, chipId, target.id, target.edge)
            return
        }
        const id = draggingTabId.value
        if (!id) return
        event.preventDefault()
        // The last dragover usually set this; the drop event itself is the last word on where the pointer is.
        updateDropTarget(event)
        const target = dropTarget.value
        const check = checkDrop(target)
        onDragEnd()
        if (check?.ok && target) terminalStore.dropTerminalPane(props.repoPath, id, target.id, target.edge)
    }

    /**
     * Drag a pane's name chip to move its shell inside the group: near another pane's edge it lands in that half, and the middle of
     * another pane swaps the two. Applied on drop, so the shells resize once.
     */
    function onPaneChipDragStart(id: string, event: DragEvent) {
        draggingPaneId.value = id
        dropHint.value = null
        dropTarget.value = null
        paneDropTarget.value = null
        if (event.dataTransfer) {
            event.dataTransfer.effectAllowed = 'move'
            event.dataTransfer.setData('text/plain', id)
        }
    }

    function onPaneChipDragEnd() {
        draggingPaneId.value = null
        paneDropTarget.value = null
        dropTarget.value = null
        focusActiveAfterLayout()
    }

    /** A click or keystroke into a pane makes it the active one, so Ctrl+W and the strip follow what the user is typing into. */
    function onPaneFocus(id: string) {
        // The inline pane-rename input lives inside the pane bar: focusing it must not switch the active
        // pane, or the activeId watcher would pull focus straight back into the shell and blur the input.
        if (renamingPaneId.value === id) return
        if (id !== activeId.value) terminalStore.setActiveTerminal(props.repoPath, id)
    }

    /** Take a shell off the split — it keeps running as a plain tab; the button unmounts, so the keyboard goes back to a shell. */
    function removeFromSplit(id: string) {
        terminalStore.removeTerminalPane(props.repoPath, id)
        focusActiveAfterLayout()
    }

    /** Right-click menu target on a pill — never activates the clicked entry. */
    const menu = ref<TerminalMenuState | null>(null)

    function openEntryMenu(entryId: string, event: MouseEvent) {
        const isGroup = groups.value.some(group => group.id === entryId)
        if (!isGroup && !tabs.value.some(tab => tab.id === entryId)) return
        menu.value = {
            x: event.clientX,
            y: event.clientY,
            target: isGroup ? { kind: 'group', groupId: entryId } : { kind: 'tab', tabId: entryId },
            label: entryLabel(entryId),
            subtitle: isGroup ? 'Group tab' : 'Terminal tab',
        }
    }

    function openPaneMenu(terminalId: string, event: MouseEvent) {
        const group = activeGroup.value
        if (!group) return
        menu.value = {
            x: event.clientX,
            y: event.clientY,
            target: { kind: 'pane', terminalId, groupId: group.id },
            label: tabLabel(terminalId),
            subtitle: 'Split pane',
        }
    }

    /** Closing the menu always hands the keyboard back to the active shell (a rename takes it a moment later). */
    function onMenuClose() {
        menu.value = null
        focusActiveAfterLayout()
    }

    function onMenuRename(target: TerminalMenuTarget) {
        if (target.kind === 'pane') startPaneRename(target.terminalId)
        else if (target.kind === 'group') startEntryRename(target.groupId)
        else startEntryRename(target.tabId)
    }

    function onMenuRemove(terminalId: string) {
        terminalStore.removeTerminalPane(props.repoPath, terminalId)
        focusActiveAfterLayout()
    }

    function onMenuDissolve(groupId: string) {
        terminalStore.dissolveTerminalGroup(props.repoPath, groupId)
        focusActiveAfterLayout()
    }

    function onMenuCloseTab(tabId: string) {
        emit('close-tab', tabId)
    }

    function onMenuCloseGroup(groupId: string) {
        emit('close-group', groupId)
    }

    const PANE_SPLITTER_PX = 6
    /** Half the gap goes to each side of a boundary, so two panes leave exactly one splitter-wide gutter. */
    const PANE_GAP_PX = PANE_SPLITTER_PX / 2

    function percent(value: number): string {
        return (value * 100).toFixed(4)
    }

    /** Absolute box of a pane from the active group's split tree (percentages), inset by its share of the gap at internal boundaries. */
    function paneStyle(id: string): Record<string, string> | undefined {
        if (!isSplit.value) return undefined
        const rect = rectOf.value.get(id)
        if (!rect) return undefined
        const left = rect.x > 1e-6 ? PANE_GAP_PX : 0
        const right = rect.x + rect.w < 1 - 1e-6 ? PANE_GAP_PX : 0
        const top = rect.y > 1e-6 ? PANE_GAP_PX : 0
        const bottom = rect.y + rect.h < 1 - 1e-6 ? PANE_GAP_PX : 0
        return {
            left: `calc(${percent(rect.x)}% + ${left}px)`,
            top: `calc(${percent(rect.y)}% + ${top}px)`,
            width: `calc(${percent(rect.w)}% - ${left + right}px)`,
            height: `calc(${percent(rect.h)}% - ${top + bottom}px)`,
        }
    }

    function paneCorners(id: string): { left: boolean; right: boolean } {
        const rect = rectOf.value.get(id)
        return rect ? paneRectCorners(rect) : { left: false, right: false }
    }

    /** One split's 6px drag line, centred on its boundary and spanning only its own region. */
    function splitterStyle(handle: PaneSplitHandle): Record<string, string> {
        if (handle.dir === 'col') {
            return {
                left: `calc(${percent(handle.x + handle.w * handle.ratio)}% - ${PANE_SPLITTER_PX / 2}px)`,
                top: `${percent(handle.y)}%`,
                width: `${PANE_SPLITTER_PX}px`,
                height: `${percent(handle.h)}%`,
            }
        }
        return {
            left: `${percent(handle.x)}%`,
            top: `calc(${percent(handle.y + handle.h * handle.ratio)}% - ${PANE_SPLITTER_PX / 2}px)`,
            width: `${percent(handle.w)}%`,
            height: `${PANE_SPLITTER_PX}px`,
        }
    }

    const viewsEl = ref<HTMLElement | null>(null)

    function startPaneResize(handle: PaneSplitHandle, event: MouseEvent) {
        const views = viewsEl.value
        if (!views) return
        event.preventDefault()
        // Same body lock as the docked strip's splitter (`beginTerminalResize` in App.vue): the pointer leaves the 6px line and crosses
        // the shells, so keep the resize cursor and keep xterm (mouse reporting to TUIs, the I-beam) out of the drag.
        document.body.style.cursor = handle.dir === 'col' ? 'col-resize' : 'row-resize'
        document.body.style.userSelect = 'none'
        document.body.classList.add('terminal-resizing')
        const box = views.getBoundingClientRect()
        const region = {
            left: box.left + handle.x * box.width,
            top: box.top + handle.y * box.height,
            width: handle.w * box.width,
            height: handle.h * box.height,
        }
        const onMove = (move: MouseEvent) => {
            const ratio =
                handle.dir === 'col' ? (move.clientX - region.left) / region.width : (move.clientY - region.top) / region.height
            terminalStore.setSplitRatio(props.repoPath, handle.path, ratio)
        }
        const onUp = () => {
            document.body.style.cursor = ''
            document.body.style.userSelect = ''
            document.body.classList.remove('terminal-resizing')
            window.removeEventListener('mousemove', onMove)
            window.removeEventListener('mouseup', onUp)
        }
        window.addEventListener('mousemove', onMove)
        window.addEventListener('mouseup', onUp)
    }

    /** Arrows move the splitter 10px (Shift: 40px), Home/End jump to the bounds — the same keys as every other splitter. */
    function onPaneSplitterKeydown(handle: PaneSplitHandle, event: KeyboardEvent) {
        const views = viewsEl.value
        if (!views) return
        const box = views.getBoundingClientRect()
        const size = handle.dir === 'col' ? handle.w * box.width : handle.h * box.height
        const step = (event.shiftKey ? 40 : 10) / Math.max(size, 1)
        const back = handle.dir === 'col' ? 'ArrowLeft' : 'ArrowUp'
        const forward = handle.dir === 'col' ? 'ArrowRight' : 'ArrowDown'
        let next: number
        if (event.key === back) next = handle.ratio - step
        else if (event.key === forward) next = handle.ratio + step
        else if (event.key === 'Home') next = MIN_PANE_RATIO
        else if (event.key === 'End') next = MAX_PANE_RATIO
        else return
        event.preventDefault()
        terminalStore.setSplitRatio(props.repoPath, handle.path, next)
    }

    defineExpose({ focusActive, renameActive, renameActivePane })
</script>

<template>
    <section
        class="terminal-panel"
        aria-label="Terminal"
        @mousedown="onPanelMouseDown">
        <header class="terminal-header">
            <span
                ref="tabStrip"
                class="terminal-tabs"
                role="tablist"
                aria-label="Terminal tabs"
                @dragover="onStripDragOver"
                @dragleave="onStripDragLeave"
                @drop="onStripDrop">
                <span
                    v-show="sliderVisible"
                    class="tab-slider"
                    :class="sliderClass"
                    :style="sliderStyle"
                    aria-hidden="true" />
                <!-- No wrapper element: the entry pills stay direct children of the strip, beside the slider and `+`. -->
                <TransitionGroup name="tab">
                    <span
                        v-for="entry in entryItems"
                        :key="entry.id"
                        :ref="el => (tabEls[entry.id] = el as HTMLElement | null)"
                        class="terminal-tab"
                        :class="{
                            active: entry.id === activeEntryId,
                            dragging: entry.id === draggingEntryId,
                            'group-tab': entry.isGroup,
                            renaming: renamingEntryId === entry.id,
                        }"
                        :title="`${entry.label} — double-click or Alt+R to rename`"
                        role="tab"
                        :aria-selected="entry.id === activeEntryId"
                        :tabindex="entry.id === activeEntryId ? 0 : -1"
                        :draggable="renamingEntryId !== entry.id"
                        @dragstart="onDragStart(entry.id, $event)"
                        @dragend="onDragEnd"
                        @click="onEntryClick(entry.id)"
                        @dblclick="onEntryDblClick(entry.id)"
                        @contextmenu.prevent.stop="openEntryMenu(entry.id, $event)"
                        @keydown="onEntryKeydown($event, entry.id)">
                        <input
                            v-if="renamingEntryId === entry.id"
                            :ref="el => (entryRenameInputs[entry.id] = el as HTMLInputElement | null)"
                            v-model="entryRenameValue"
                            class="terminal-tab-rename"
                            type="text"
                            maxlength="40"
                            @keydown.enter.prevent="onEntryRenameEnter"
                            @keydown.esc.prevent="onEntryRenameEscape"
                            @blur="commitEntryRename" />
                        <span
                            v-if="entry.isGroup"
                            class="terminal-tab-split"
                            aria-hidden="true">
                            <i-lucide-columns2
                                width="12"
                                height="12" />
                        </span>
                        <!-- Stays rendered under the rename field so the pill keeps its width while renaming. -->
                        <span class="terminal-tab-label">
                            {{ entry.label }}
                        </span>
                        <button
                            class="terminal-tab-close"
                            tabindex="-1"
                            :title="`Close ${entry.label}`"
                            :aria-label="`Close ${entry.label}`"
                            @click.stop="onEntryClose(entry.id)"
                            @dblclick.stop>
                            <CloseXIcon />
                        </button>
                    </span>
                </TransitionGroup>
                <button
                    class="terminal-tab-add"
                    :title="atCap ? `Maximum ${terminalStore.maxPerRepo} terminals per repo` : 'New terminal'"
                    :disabled="atCap"
                    @click="emit('add-tab')">
                    <i-lucide-plus
                        width="15"
                        height="15" />
                </button>
            </span>
            <span class="terminal-actions">
                <!-- The repo's current branch sits in front of the font stepper, tinted with its session (tab) color. -->
                <BranchChip
                    v-if="currentBranch"
                    :branch="currentBranch"
                    :color="branchColor" />
                <!-- Two diff-view style pills: the font stepper and the panel controls stay separate. -->
                <span class="segmented">
                    <button
                        class="icon-btn terminal-font-btn"
                        :title="fontStep.title"
                        :disabled="fontStep.shrink"
                        @click="ui.stepTerminalFontSize(-1)">
                        A−
                    </button>
                    <button
                        class="icon-btn terminal-font-btn"
                        :title="fontStep.title"
                        :disabled="fontStep.grow"
                        @click="ui.stepTerminalFontSize(1)">
                        A+
                    </button>
                </span>
                <span class="segmented diff-header-actions">
                    <button
                        class="icon-btn terminal-hide-btn"
                        title="Hide panel (shells keep running)"
                        @click="emit('hide')">
                        <i-lucide-chevron-down
                            width="15"
                            height="15" />
                    </button>
                    <button
                        class="icon-btn"
                        :class="{ active: expanded }"
                        :title="expanded ? 'Exit full height (Alt+Enter)' : 'Full height (Alt+Enter)'"
                        @click="emit('toggle-expand')">
                        <i-lucide-minimize
                            v-if="expanded"
                            width="15"
                            height="15" />
                        <i-lucide-maximize
                            v-else
                            width="15"
                            height="15" />
                    </button>
                    <button
                        class="icon-btn danger diff-close-btn"
                        :title="closePanelTitle"
                        @click="emit('close')">
                        <CloseXIcon />
                    </button>
                </span>
            </span>
        </header>
        <!-- Panes stay in tab order in the DOM; the active entry's panes are shown and a group lays them out absolutely. -->
        <div
            ref="viewsEl"
            class="terminal-views"
            :class="{ split: isSplit, 'drop-targeting': !!dropTarget }"
            @dragover="onViewsDragOver"
            @dragleave="onViewsDragLeave"
            @drop="onViewsDrop">
            <div
                v-for="tab in tabs"
                :key="tab.id"
                v-show="paneIds.includes(tab.id)"
                class="terminal-pane"
                :class="{
                    'active-pane': tab.id === activeId,
                    'pane-dragging': tab.id === draggingPaneId,
                    'pane-drop-target': tab.id === paneDropTarget,
                    'drop-target-pane': dropTarget?.id === tab.id,
                    'corner-bottom-left': paneCorners(tab.id).left,
                    'corner-bottom-right': paneCorners(tab.id).right,
                }"
                :data-pane-id="tab.id"
                :style="paneStyle(tab.id)"
                @focusin="onPaneFocus(tab.id)">
                <div
                    v-if="activeGroup"
                    class="terminal-pane-bar">
                    <input
                        v-if="renamingPaneId === tab.id"
                        :ref="el => (paneRenameInputs[tab.id] = el as HTMLInputElement | null)"
                        v-model="paneRenameValue"
                        class="terminal-pane-rename"
                        type="text"
                        maxlength="40"
                        @keydown.enter.prevent="onPaneRenameEnter"
                        @keydown.esc.prevent="onPaneRenameEscape"
                        @blur="commitPaneRename" />
                    <span
                        v-else
                        class="terminal-pane-label"
                        draggable="true"
                        :title="`${tabLabel(tab.id)} — double-click to rename, drag to a pane edge to move, its centre to swap`"
                        @dragstart="onPaneChipDragStart(tab.id, $event)"
                        @dragend="onPaneChipDragEnd"
                        @dblclick.stop="startPaneRename(tab.id)"
                        @contextmenu.prevent.stop="openPaneMenu(tab.id, $event)">
                        {{ tabLabel(tab.id) }}
                    </span>
                    <button
                        class="terminal-pane-unsplit"
                        tabindex="-1"
                        title="Remove from split — the shell keeps running"
                        @click="removeFromSplit(tab.id)">
                        <i-lucide-minimize-2
                            width="12"
                            height="12" />
                        Remove from split
                    </button>
                </div>
                <TerminalView
                    :ref="el => (views[tab.id] = el as { focus: () => void } | null)"
                    :repo-path="repoPath"
                    :terminal-id="tab.id"
                    :visible="visible && paneIds.includes(tab.id)"
                    @title="onShellTitle(tab.id, $event)"
                    @exit="emit('exit', tab.id)" />
                <!-- Result ghost: only the new half is drawn, so the pointed pane's live content stays visible. -->
                <div
                    v-if="ghostTarget?.id === tab.id"
                    class="terminal-drop-ghost"
                    :class="[
                        ghostTarget.edge === 'left' || ghostTarget.edge === 'right' ? 'col' : 'row',
                        { 'new-first': ghostTarget.edge === 'left' || ghostTarget.edge === 'top' },
                    ]"
                    aria-hidden="true">
                    <div class="terminal-drop-ghost-gutter"></div>
                    <div class="terminal-drop-ghost-new">
                        <span class="terminal-pane-label">{{ dropLabel }}</span>
                        <span class="terminal-drop-ghost-meta">
                            {{ dropCount }} panes · {{ EDGE_LABELS[ghostTarget.edge] }}
                        </span>
                        <span class="terminal-drop-ghost-tag">{{ movingPaneId ? 'MOVED' : 'NEW' }}</span>
                    </div>
                </div>
                <span
                    v-if="dropHint && !dropHint.ok && dropTarget?.id === tab.id"
                    class="terminal-drop-blocked-frame"
                    aria-hidden="true" />
                <span
                    v-if="movingPaneId === tab.id && (dropTarget || paneDropTarget)"
                    class="terminal-drop-source-tag"
                    aria-hidden="true">
                    MOVING
                </span>
            </div>
            <div
                v-for="handle in handles"
                :key="handle.path.join('-')"
                class="terminal-pane-splitter"
                :class="handle.dir === 'col' ? 'col' : 'row'"
                :style="splitterStyle(handle)"
                role="separator"
                :aria-orientation="handle.dir === 'col' ? 'vertical' : 'horizontal'"
                :aria-label="handle.dir === 'col' ? 'Resize terminal columns' : 'Resize terminal rows'"
                :aria-valuenow="Math.round(handle.ratio * 100)"
                :aria-valuemin="MIN_PANE_RATIO * 100"
                :aria-valuemax="MAX_PANE_RATIO * 100"
                tabindex="0"
                title="Drag to resize — double-click to reset"
                @mousedown="startPaneResize(handle, $event)"
                @dblclick="terminalStore.setSplitRatio(repoPath, handle.path, 0.5)"
                @keydown="onPaneSplitterKeydown(handle, $event)" />
            <span
                v-if="dropHint && !dropHint.ok"
                class="terminal-drop-blocked-pill"
                aria-hidden="true">
                {{ dropHint.text }}
            </span>
        </div>
        <TerminalTabContextMenu
            :menu="menu"
            @close="onMenuClose"
            @rename="onMenuRename"
            @remove="onMenuRemove"
            @dissolve="onMenuDissolve"
            @close-tab="onMenuCloseTab"
            @close-group="onMenuCloseGroup" />
    </section>
</template>
