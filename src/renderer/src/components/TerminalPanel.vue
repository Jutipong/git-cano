<script setup lang="ts">
    import { computed, nextTick, ref, watch } from 'vue'
    import ILucideChevronDown from '~icons/lucide/chevron-down'
    import ILucideMaximize from '~icons/lucide/maximize'
    import ILucideMinimize from '~icons/lucide/minimize'
    import ILucideMinimize2 from '~icons/lucide/minimize-2'
    import ILucidePlus from '~icons/lucide/plus'

    import { useRepoStore } from '../stores/repo'
    import { useTerminalStore } from '../stores/terminal'
    import { useUiStore, TERMINAL_FONT_SIZE_OPTIONS } from '../stores/ui'
    import { isWindows } from '../utils/shortcuts'
    import { useTabSlider } from '../utils/tabSlider'
    import { MAX_PANE_RATIO, MAX_TERMINAL_PANES, MIN_PANE_RATIO, paneBottomCorners, paneGridArea, visiblePanes } from '../utils/terminalTabs'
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

    const tabs = computed(() => terminalStore.repoTerminals(props.repoPath)?.tabs ?? [])
    const activeId = computed(() => terminalStore.repoTerminals(props.repoPath)?.activeId ?? null)
    const atCap = computed(() => tabs.value.length >= terminalStore.maxPerRepo)
    /**
     * Shells on screen, in grid order. More than one turns `.terminal-views` into the split grid; a tab outside the split is shown alone
     * while the store keeps the split for when one of its shells is active again.
     */
    const paneIds = computed(() => visiblePanes(terminalStore.repoTerminals(props.repoPath)?.paneIds ?? [], activeId.value))
    const isSplit = computed(() => paneIds.value.length > 1)
    const colRatio = computed(() => terminalStore.repoTerminals(props.repoPath)?.colRatio ?? 0.5)
    const rowRatio = computed(() => terminalStore.repoTerminals(props.repoPath)?.rowRatio ?? 0.5)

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
        terminalStore.renameTerminalTab(props.repoPath, id, renameValue.value)
        cancelRename()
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

    function onDragEnd() {
        draggingId.value = null
        dropHint.value = null
    }

    /** Dropping a dragged tab on the shell area shows it next to the others; the hint says whether this drop would do anything. */
    const dropHint = ref<{ ok: boolean; text: string } | null>(null)

    function checkDrop(): { ok: boolean; text: string } | null {
        const id = draggingId.value
        if (!id) return null
        if (paneIds.value.includes(id)) return { ok: false, text: 'Already on screen' }
        if (paneIds.value.length >= MAX_TERMINAL_PANES) {
            return { ok: false, text: `Up to ${MAX_TERMINAL_PANES} terminals side by side — remove one first` }
        }
        return { ok: true, text: `Drop to show side by side · ${paneIds.value.length + 1}/${MAX_TERMINAL_PANES}` }
    }

    /**
     * A droppable tab previews the layout after the drop: the panes on screen in their new places and the new one (always last, as
     * `addPane` does) as a striped slot. The preview is its own layer over the real grid, so the live shells never resize mid-drag.
     */
    const ghostCount = computed(() => paneIds.value.length + 1)
    const ghostGridStyle = computed(() => gridTracks(ghostCount.value))

    function onViewsDragOver(event: DragEvent) {
        const check = checkDrop()
        dropHint.value = check
        if (!check?.ok) return
        event.preventDefault()
        if (event.dataTransfer) event.dataTransfer.dropEffect = 'move'
    }

    function onViewsDragLeave(event: DragEvent) {
        // dragleave also fires when the pointer crosses into a child (a pane, the xterm) — only a real exit clears the hint.
        const views = event.currentTarget as HTMLElement
        if (!views.contains(event.relatedTarget as Node | null)) dropHint.value = null
    }

    function onViewsDrop(event: DragEvent) {
        event.preventDefault()
        const id = draggingId.value
        onDragEnd()
        // The activeId watcher hands the keyboard to the dropped shell.
        if (id) terminalStore.addTerminalPane(props.repoPath, id)
    }

    /** Drag a pane's name chip onto another pane to swap their places; the swap lands on drop, so the shells resize once. */
    const draggingPaneId = ref<string | null>(null)
    const paneDropTarget = ref<string | null>(null)

    function onPaneChipDragStart(id: string, event: DragEvent) {
        draggingPaneId.value = id
        if (event.dataTransfer) {
            event.dataTransfer.effectAllowed = 'move'
            event.dataTransfer.setData('text/plain', id)
        }
    }

    function onPaneDragOver(id: string, event: DragEvent) {
        const from = draggingPaneId.value
        if (!from) return
        event.preventDefault()
        if (event.dataTransfer) event.dataTransfer.dropEffect = 'move'
        paneDropTarget.value = from === id ? null : id
    }

    function onPaneDrop(id: string) {
        const from = draggingPaneId.value
        if (from) terminalStore.swapTerminalPanes(props.repoPath, from, id)
        onPaneChipDragEnd()
    }

    function onPaneChipDragEnd() {
        draggingPaneId.value = null
        paneDropTarget.value = null
    }

    /** A click or keystroke into a pane makes it the active one, so Ctrl+W and the tab strip follow what the user is typing into. */
    function onPaneFocus(id: string) {
        if (id !== activeId.value) terminalStore.setActiveTerminal(props.repoPath, id)
    }

    function paneArea(id: string): string | undefined {
        if (!isSplit.value) return undefined
        return paneGridArea(paneIds.value.indexOf(id), paneIds.value.length)
    }

    function paneCorners(id: string): { left: boolean; right: boolean } {
        if (!isSplit.value || !paneIds.value.includes(id)) return { left: false, right: false }
        return paneBottomCorners(paneIds.value.indexOf(id), paneIds.value.length)
    }

    const PANE_SPLITTER_PX = 6

    /** Integer fr shares (scaled ×1000) — float shares can sum just under 1fr, which leaves part of the grid unused. */
    function track(ratio: number): string {
        const first = Math.round(ratio * 1000)
        return `minmax(0, ${first}fr) ${PANE_SPLITTER_PX}px minmax(0, ${1000 - first}fr)`
    }

    function gridTracks(count: number) {
        return {
            gridTemplateColumns: track(colRatio.value),
            gridTemplateRows: count >= 3 ? track(rowRatio.value) : 'minmax(0, 1fr)',
        }
    }

    const gridStyle = computed(() => (isSplit.value ? gridTracks(paneIds.value.length) : undefined))

    /** The column splitter runs the full height only when both rows are split; with three panes the bottom one spans it. */
    const colSplitterArea = computed(() => (paneIds.value.length === 4 ? '1 / 2 / 4 / 3' : '1 / 2 / 2 / 3'))

    const viewsEl = ref<HTMLElement | null>(null)

    function startPaneResize(axis: 'col' | 'row', event: MouseEvent) {
        const views = viewsEl.value
        if (!views) return
        event.preventDefault()
        const rect = views.getBoundingClientRect()
        const onMove = (move: MouseEvent) => {
            const ratio = axis === 'col' ? (move.clientX - rect.left) / rect.width : (move.clientY - rect.top) / rect.height
            terminalStore.setPaneRatio(props.repoPath, axis, ratio)
        }
        const onUp = () => {
            window.removeEventListener('mousemove', onMove)
            window.removeEventListener('mouseup', onUp)
        }
        window.addEventListener('mousemove', onMove)
        window.addEventListener('mouseup', onUp)
    }

    /** Arrows move the splitter 10px (Shift: 40px), Home/End jump to the bounds — the same keys as every other splitter. */
    function onPaneSplitterKeydown(axis: 'col' | 'row', event: KeyboardEvent) {
        const views = viewsEl.value
        if (!views) return
        const size = axis === 'col' ? views.clientWidth : views.clientHeight
        const current = axis === 'col' ? colRatio.value : rowRatio.value
        const step = (event.shiftKey ? 40 : 10) / Math.max(size, 1)
        const back = axis === 'col' ? 'ArrowLeft' : 'ArrowUp'
        const forward = axis === 'col' ? 'ArrowRight' : 'ArrowDown'
        let next: number
        if (event.key === back) next = current - step
        else if (event.key === forward) next = current + step
        else if (event.key === 'Home') next = MIN_PANE_RATIO
        else if (event.key === 'End') next = MAX_PANE_RATIO
        else return
        event.preventDefault()
        terminalStore.setPaneRatio(props.repoPath, axis, next)
    }

    defineExpose({ focusActive, renameActive })
</script>

<template>
    <section
        class="terminal-panel"
        aria-label="Terminal">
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
        <!-- Panes stay in tab order in the DOM; with more than one on screen, grid-area places each in the split grid. -->
        <div
            ref="viewsEl"
            class="terminal-views"
            :class="{ split: isSplit, 'drop-ready': dropHint?.ok, 'drop-blocked': dropHint && !dropHint.ok }"
            :style="gridStyle"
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
                    'corner-bottom-left': paneCorners(tab.id).left,
                    'corner-bottom-right': paneCorners(tab.id).right,
                }"
                :style="{ gridArea: paneArea(tab.id) }"
                @focusin="onPaneFocus(tab.id)"
                @dragover="onPaneDragOver(tab.id, $event)"
                @drop="onPaneDrop(tab.id)">
                <div
                    v-if="isSplit"
                    class="terminal-pane-bar">
                    <span
                        class="terminal-pane-label"
                        draggable="true"
                        :title="`${tabLabel(tab.id)} — drag onto another pane to swap`"
                        @dragstart="onPaneChipDragStart(tab.id, $event)"
                        @dragend="onPaneChipDragEnd">
                        {{ tabLabel(tab.id) }}
                    </span>
                    <button
                        class="terminal-pane-unsplit"
                        tabindex="-1"
                        title="Remove from split — the shell keeps running"
                        @click="terminalStore.removeTerminalPane(repoPath, tab.id)">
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
                    @exit="emit('exit', tab.id)" />
            </div>
            <div
                v-if="isSplit"
                class="terminal-pane-splitter col"
                :style="{ gridArea: colSplitterArea }"
                role="separator"
                aria-orientation="vertical"
                aria-label="Resize terminal columns"
                :aria-valuenow="Math.round(colRatio * 100)"
                :aria-valuemin="MIN_PANE_RATIO * 100"
                :aria-valuemax="MAX_PANE_RATIO * 100"
                tabindex="0"
                title="Drag to resize — double-click to reset"
                @mousedown="startPaneResize('col', $event)"
                @dblclick="terminalStore.setPaneRatio(repoPath, 'col', 0.5)"
                @keydown="onPaneSplitterKeydown('col', $event)" />
            <div
                v-if="paneIds.length >= 3"
                class="terminal-pane-splitter row"
                style="grid-area: 2 / 1 / 3 / 4"
                role="separator"
                aria-orientation="horizontal"
                aria-label="Resize terminal rows"
                :aria-valuenow="Math.round(rowRatio * 100)"
                :aria-valuemin="MIN_PANE_RATIO * 100"
                :aria-valuemax="MAX_PANE_RATIO * 100"
                tabindex="0"
                title="Drag to resize — double-click to reset"
                @mousedown="startPaneResize('row', $event)"
                @dblclick="terminalStore.setPaneRatio(repoPath, 'row', 0.5)"
                @keydown="onPaneSplitterKeydown('row', $event)" />
            <div
                v-if="dropHint?.ok"
                class="terminal-drop-ghost"
                :style="ghostGridStyle">
                <div
                    v-for="(id, index) in paneIds"
                    :key="id"
                    class="terminal-drop-ghost-pane"
                    :style="{ gridArea: paneGridArea(index, ghostCount) }">
                    <span class="terminal-pane-label">{{ tabLabel(id) }}</span>
                </div>
                <div
                    class="terminal-drop-hint"
                    :style="{ gridArea: paneGridArea(paneIds.length, ghostCount) }">
                    <strong>{{ draggingId ? tabLabel(draggingId) : '' }}</strong>
                    <small>{{ dropHint.text }}</small>
                </div>
            </div>
            <div
                v-else-if="dropHint"
                class="terminal-drop-hint blocked">
                {{ dropHint.text }}
            </div>
        </div>
    </section>
</template>
