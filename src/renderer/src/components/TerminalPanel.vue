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
    import { useTabSlider } from '../utils/tabSlider'
    import {
        MAX_PANE_RATIO,
        MAX_TERMINAL_PANES,
        MIN_PANE_RATIO,
        layoutRects,
        paneEdgeAt,
        paneLayoutIds,
        paneRectCorners,
        splitHandles,
        visiblePanes,
        type PaneEdge,
        type PaneSplitHandle,
    } from '../utils/terminalTabs'
    import BranchChip from './BranchChip.vue'
    import CloseXIcon from './CloseXIcon.vue'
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
        (e: 'exit', id: string): void
        (e: 'toggle-expand'): void
        (e: 'hide'): void
    }>()

    const terminalStore = useTerminalStore()
    const repoStore = useRepoStore()
    const ui = useUiStore()

    const state = computed(() => terminalStore.repoTerminals(props.repoPath))
    const tabs = computed(() => state.value?.tabs ?? [])
    const activeId = computed(() => state.value?.activeId ?? null)
    const atCap = computed(() => tabs.value.length >= terminalStore.maxPerRepo)
    /**
     * Shells on screen, in reading order. The split layout holds the panes; a tab outside it is shown alone while the store keeps the
     * split for when one of its shells is active again.
     */
    const layout = computed(() => state.value?.layout ?? null)
    const layoutIds = computed(() => paneLayoutIds(layout.value))
    /** Tabs that own a pane in the split — the badge stays on them while a tab outside the split is shown alone. */
    const splitIds = computed(() => (layout.value?.kind === 'split' ? layoutIds.value : []))
    const paneIds = computed(() => visiblePanes(layoutIds.value, activeId.value))
    const isSplit = computed(() => paneIds.value.length > 1)
    const rects = computed(() => (isSplit.value && layout.value ? layoutRects(layout.value) : []))
    const rectOf = computed(() => new Map(rects.value.map(rect => [rect.id, rect])))
    const handles = computed(() => (isSplit.value && layout.value ? splitHandles(layout.value) : []))

    /**
     * The branch this panel's repo is on. Read from the repo tab list, not the active-repo global — panels stay mounted for repos that are
     * not on screen, and each must keep showing its own branch.
     */
    const currentBranch = computed(() => repoStore.tabs.find(tab => tab.path === props.repoPath)?.status.branch ?? '')
    /** Same session color the repo tab and the sidebar's current-branch dot use. */
    const branchColor = computed(() => ui.repoTabColors[props.repoPath] ?? null)

    // Sliding active-tab ring, like the repo tabs, in this repo's tab color.
    const tabStrip = ref<HTMLElement | null>(null)
    const { sliderVisible, sliderClass, sliderStyle } = useTabSlider(
        tabStrip,
        '.terminal-tab',
        () => `${activeId.value}\n${tabs.value.map(tab => tab.id).join('\n')}`,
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

    /** Clicking a tab shows that shell and hands it the keyboard — a shell you can't type into is useless. */
    function activate(id: string) {
        terminalStore.setActiveTerminal(props.repoPath, id)
        void nextTick(() => views.value[id]?.focus())
    }

    /**
     * The whole pill is the click target, like the repo tabs — the label is a plain span and the ✕ stops its own clicks, so a press
     * anywhere on the tab switches shells instead of only landing on the text. Guarded while THIS tab is being renamed: `activate` below
     * would pull the caret back out of the inline rename input.
     */
    function onTabClick(id: string) {
        if (renamingId.value === id) return
        activate(id)
    }

    /** Arrow keys move between pills without stealing the keyboard from the strip into the shell. */
    let keyboardTabNav = false
    function onTabKeydown(event: KeyboardEvent, id: string) {
        if (renamingId.value === id) return
        const list = tabs.value
        const index = list.findIndex(tab => tab.id === id)
        if (index < 0) return
        let next = index
        if (event.key === 'ArrowLeft') next = (index - 1 + list.length) % list.length
        else if (event.key === 'ArrowRight') next = (index + 1) % list.length
        else if (event.key === 'Home') next = 0
        else if (event.key === 'End') next = list.length - 1
        else if (event.key === 'Enter' || event.key === ' ') {
            event.preventDefault()
            activate(id)
            return
        } else return
        event.preventDefault()
        keyboardTabNav = true
        activate(list[next].id)
        void nextTick(() => tabEls.value[list[next].id]?.focus())
    }

    /** Double-click anywhere on the pill starts a rename; the guard keeps the input's own word-select from restarting it. */
    function onTabDblClick(id: string) {
        if (renamingId.value === id) return
        startRename(id)
    }

    const views = ref<Record<string, { focus: () => void } | null>>({})
    /** Tab pills by id — the strip scrolls once the tabs overflow it, so the active one has to follow. */
    const tabEls = ref<Record<string, HTMLElement | null>>({})

    // The active tab can also change without a click (closing the showing tab hands over to its
    // neighbour, Ctrl+Tab cycles) — keep the keyboard on whatever is on screen and its pill in view.
    watch(activeId, id => {
        if (!id) return
        const keepOnStrip = keyboardTabNav
        keyboardTabNav = false
        void nextTick(() => {
            if (!keepOnStrip) views.value[id]?.focus()
            tabEls.value[id]?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
        })
    })

    /**
     * Called when the panel is shown again (Ctrl+` / palette / toolbar) and when Ctrl+` takes the keyboard back from another pane — hidden
     * panels are `display: none`, which blurs the xterm textarea, so the keyboard has to come back explicitly.
     */
    function focusActive() {
        const id = activeId.value
        if (id) views.value[id]?.focus()
    }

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

    /** Double-click a tab label to rename it; Enter/blur confirms, Esc restores the derived name. */
    const renamingId = ref<string | null>(null)
    const renameValue = ref('')
    // A ref inside v-for is collected as an array (ref_for), so the input is addressed per tab id —
    // same keyed function-ref pattern as `views` below.
    const renameInputs = ref<Record<string, HTMLInputElement | null>>({})

    function startRename(id: string) {
        renamingId.value = id
        renameValue.value = tabLabel(id)
        void nextTick(() => {
            const input = renameInputs.value[id]
            input?.focus()
            input?.select()
        })
    }

    function commitRename() {
        const id = renamingId.value
        if (!id) return
        // An untouched field must not pin the program's title (or "cmd 1") as a fixed name — the label would stop following the shell.
        if (renameValue.value.trim() !== tabLabel(id)) terminalStore.renameTerminalTab(props.repoPath, id, renameValue.value)
        cancelRename()
    }

    function onShellTitle(id: string, title: string) {
        terminalStore.setTerminalTitle(props.repoPath, id, title)
    }

    function cancelRename() {
        renamingId.value = null
        renameValue.value = ''
    }

    // Enter / Esc hand the keyboard back to the shell — otherwise the input unmounts and focus drops to <body>.
    // Blur keeps plain commitRename: the user clicked somewhere else on purpose.
    function onRenameEnter() {
        commitRename()
        focusActive()
    }

    function onRenameEscape() {
        cancelRename()
        focusActive()
    }

    /** Alt+R (App.vue) — the keyboard twin of double-clicking the active tab. */
    function renameActive() {
        const id = activeId.value
        if (!id || renamingId.value === id) return
        startRename(id)
    }

    /** Drag tabs like the repo tabs — the id (and its live shell) travels with the tab. */
    const draggingId = ref<string | null>(null)

    function onDragStart(id: string, event: DragEvent) {
        draggingId.value = id
        if (event.dataTransfer) {
            event.dataTransfer.effectAllowed = 'move'
            event.dataTransfer.setData('text/plain', id)
        }
    }

    function onDragOver(index: number, event: DragEvent) {
        event.preventDefault()
        if (event.dataTransfer) event.dataTransfer.dropEffect = 'move'
        const fromId = draggingId.value
        if (!fromId || renamingId.value) return
        const from = tabs.value.findIndex(tab => tab.id === fromId)
        if (from < 0) return
        const rect = (event.currentTarget as HTMLElement).getBoundingClientRect()
        const side = event.clientX < rect.left + rect.width / 2 ? 'before' : 'after'
        const insertion = side === 'before' ? index : index + 1
        const to = insertion - (from < insertion ? 1 : 0)
        if (to !== from && to >= 0 && to < tabs.value.length) terminalStore.reorderTerminals(props.repoPath, from, to)
    }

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
        draggingId.value = null
        dropHint.value = null
        dropTarget.value = null
        focusActiveAfterLayout()
    }

    /** Dropping an off-screen tab on a shell edge splits that pane; a tab already in the split is blocked (its pane name owns moves). */
    const dropHint = ref<{ ok: boolean; text: string } | null>(null)
    /** The pane and edge the pointer points at while a tab is dragged — the striped half shows where that shell will go. */
    const dropTarget = ref<{ id: string; edge: PaneEdge } | null>(null)
    /** The shell being dragged by its pane chip (the swap/move gesture), and the pane it would swap with. */
    const draggingPaneId = ref<string | null>(null)
    const paneDropTarget = ref<string | null>(null)

    /**
     * Whether the current tab drag can land: an off-screen shell splits the target (unless the split is full). A shell that is already
     * on screen is left to its pane name chip, so its tab pill cannot move it between panes again.
     */
    function checkDrop(target: { id: string; edge: PaneEdge } | null): { ok: boolean; text: string } | null {
        const id = draggingId.value
        if (!id || !target) return null
        if (paneIds.value.includes(id)) return { ok: false, text: 'Already in split — drag its pane name to move it' }
        if (paneIds.value.length >= MAX_TERMINAL_PANES) {
            return { ok: false, text: `Full ${MAX_TERMINAL_PANES}/${MAX_TERMINAL_PANES} — remove a pane first` }
        }
        return { ok: true, text: `Drop to split · ${paneIds.value.length + 1}/${MAX_TERMINAL_PANES}` }
    }

    /** Panes on screen after the drop: a move keeps the count, an off-screen shell adds one. */
    const dropCount = computed(() => {
        if (draggingPaneId.value) return paneIds.value.length
        const id = draggingId.value
        return id && paneIds.value.includes(id) ? paneIds.value.length : paneIds.value.length + 1
    })

    /** Label on the ghost's new half — whichever shell is being dragged. */
    const dropLabel = computed(() => {
        const id = draggingId.value ?? draggingPaneId.value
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
     * The target under the pointer, for either drag gesture: a tab splits/moves to the nearest edge, while a pane chip uses the same
     * edges to move and the middle of another pane to swap.
     */
    function updateDropTarget(event: DragEvent) {
        const chipId = draggingPaneId.value
        if (!draggingId.value && !chipId) {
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
        if (!draggingId.value) {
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
        const id = draggingId.value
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
     * Drag a pane's name chip to move its shell: near another pane's edge it lands in that half, and the middle of another pane swaps
     * the two. Applied on drop, so the shells resize once.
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

    /** A click or keystroke into a pane makes it the active one, so Ctrl+W and the tab strip follow what the user is typing into. */
    function onPaneFocus(id: string) {
        if (id !== activeId.value) terminalStore.setActiveTerminal(props.repoPath, id)
    }

    /** Take a shell off the split — it keeps running as a plain tab; the button unmounts, so the keyboard goes back to a shell. */
    function removeFromSplit(id: string) {
        terminalStore.removeTerminalPane(props.repoPath, id)
        focusActiveAfterLayout()
    }

    const PANE_SPLITTER_PX = 6
    /** Half the gap goes to each side of a boundary, so two panes leave exactly one splitter-wide gutter. */
    const PANE_GAP_PX = PANE_SPLITTER_PX / 2

    function percent(value: number): string {
        return (value * 100).toFixed(4)
    }

    /** Absolute box of a pane from the split tree (percentages), inset by its share of the gap at internal boundaries. */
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

    defineExpose({ focusActive, renameActive })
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
                aria-label="Terminal tabs">
                <span
                    v-show="sliderVisible"
                    class="tab-slider"
                    :class="sliderClass"
                    :style="sliderStyle"
                    aria-hidden="true" />
                <span
                    v-for="tab in tabs"
                    :key="tab.id"
                    :ref="el => (tabEls[tab.id] = el as HTMLElement | null)"
                    class="terminal-tab"
                    :class="{
                        active: tab.id === activeId,
                        dragging: tab.id === draggingId,
                        'in-view': isSplit && paneIds.includes(tab.id),
                        'split-member': splitIds.includes(tab.id),
                        renaming: renamingId === tab.id,
                    }"
                    :title="`${tabLabel(tab.id)} — double-click or Alt+R to rename`"
                    role="tab"
                    :aria-selected="tab.id === activeId"
                    :tabindex="tab.id === activeId ? 0 : -1"
                    :draggable="renamingId !== tab.id"
                    @dragstart="onDragStart(tab.id, $event)"
                    @dragover="onDragOver(tabs.indexOf(tab), $event)"
                    @dragend="onDragEnd"
                    @click="onTabClick(tab.id)"
                    @dblclick="onTabDblClick(tab.id)"
                    @keydown="onTabKeydown($event, tab.id)">
                    <input
                        v-if="renamingId === tab.id"
                        :ref="el => (renameInputs[tab.id] = el as HTMLInputElement | null)"
                        v-model="renameValue"
                        class="terminal-tab-rename"
                        type="text"
                        maxlength="40"
                        @keydown.enter.prevent="onRenameEnter"
                        @keydown.esc.prevent="onRenameEscape"
                        @blur="commitRename" />
                    <span
                        v-if="splitIds.includes(tab.id)"
                        class="terminal-tab-split"
                        aria-hidden="true">
                        <i-lucide-columns2
                            width="12"
                            height="12" />
                    </span>
                    <!-- Stays rendered under the rename field so the pill keeps its width while renaming. -->
                    <span class="terminal-tab-label">
                        {{ tabLabel(tab.id) }}
                    </span>
                    <button
                        class="terminal-tab-close"
                        tabindex="-1"
                        :title="`Close ${tabLabel(tab.id)}`"
                        :aria-label="`Close ${tabLabel(tab.id)}`"
                        @click.stop="emit('close-tab', tab.id)"
                        @dblclick.stop>
                        <CloseXIcon />
                    </button>
                </span>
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
        <!-- Panes stay in tab order in the DOM; with more than one on screen, the split tree gives each an absolute box. -->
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
                    v-if="isSplit"
                    class="terminal-pane-bar">
                    <span
                        class="terminal-pane-label"
                        draggable="true"
                        :title="`${tabLabel(tab.id)} — drag to a pane edge to move, its centre to swap`"
                        @dragstart="onPaneChipDragStart(tab.id, $event)"
                        @dragend="onPaneChipDragEnd">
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
                            {{ dropCount }}/{{ MAX_TERMINAL_PANES }} · {{ EDGE_LABELS[ghostTarget.edge] }}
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
    </section>
</template>
