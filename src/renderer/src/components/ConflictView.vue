<script setup lang="ts">
    import { errorMessage } from '@shared/errors'
    import { nextTick, computed, ref, watch, inject } from 'vue'
    import ILucideAlertTriangle from '~icons/lucide/alert-triangle'
    import ILucideArrowDown from '~icons/lucide/arrow-down'
    import ILucideArrowUp from '~icons/lucide/arrow-up'
    import ILucideCheck from '~icons/lucide/check'
    import ILucideMaximize from '~icons/lucide/maximize'
    import ILucideMinimize from '~icons/lucide/minimize'
    import ILucidePencil from '~icons/lucide/pencil'
    import ILucideRotateCcw from '~icons/lucide/rotate-ccw'
    import ILucideSave from '~icons/lucide/save'

    import { useRepoStore } from '../stores/repo'
    import { useUiStore } from '../stores/ui'
    import { useUiTransientStore, type ToastKind } from '../stores/uiTransient'
    import { confirmDialog } from '../utils/confirm'
    import { beginPersistenceBurst, endPersistenceBurst } from '../utils/persistStorage'
    import {
        allSidesPicked,
        annotateConflictMatches,
        blockChoice,
        blockPicked,
        conflictDisplayRows,
        conflictOutputLines,
        linePicked,
        parseConflictBlocks,
        takeBothSides,
        takeSideOfBlock,
        toggleAllSidePicks,
        toggleLinePick,
        toggleSidePick,
        type ConflictBlock,
    } from '../utils/conflict'
    import { highlightLine, computeLineStates, highlightLineAt } from '../utils/highlight'
    import { buildPrefix, windowFor } from '../utils/virtual'
    import CloseXIcon from './CloseXIcon.vue'
    import ThinkSpinner from './ThinkSpinner.vue'

    import type { ConflictVersions, DiffLine } from '@shared/types'

    interface Props {
        file: { path: string } | null
        refresh?: () => Promise<unknown>
    }
    const props = defineProps<Props>()
    const emit = defineEmits<{ (e: 'close'): void }>()
    const notify = inject<(m: string, t?: ToastKind) => void>('notify', () => {})

    const ui = useUiStore()
    const uiTransient = useUiTransientStore()
    const repoStore = useRepoStore()

    const loading = ref(false)
    const isFullscreen = ref(false)
    // App.vue's Alt+Enter (the terminal panel's full-height gesture) toggles this when the conflict view is the overlay on top.
    defineExpose({ toggleFullscreen: () => (isFullscreen.value = !isFullscreen.value) })
    /** Working-tree content (contains the conflict markers). */
    const worktree = ref('')
    const versions = ref<ConflictVersions | null>(null)
    const blocks = ref<ConflictBlock[]>([])
    /** Conflict the prev/next navigation points at (-1 = none yet). */
    const currentBlock = ref(-1)
    /**
     * Manual output editing (GitKraken-style "type in the output box to fine-tune"). null = output is driven by the picks; a string = the
     * user took over and edits by hand (picks no longer change the output until the edits are discarded). Declared before loadConflict
     * because the immediate watch runs during setup.
     */
    const manualOutput = ref<string | null>(null)

    // ---- virtualization state (declared before loadConflict — the immediate watch runs during setup) ----

    // Conflict rows: 20px base line-height (.diff-line pre / .ln in styles.css); the first row of
    // every block reserves 26px on top for its hunk header (modern-ui.css .conflict-line.blk-start).
    const CONFLICT_ROW_H = 20
    const BLOCK_BANNER_H = 26
    /** Unresolved-block placeholder card height in the output pane (must match .out-gap height). */
    const OUTPUT_GAP_H = 64
    const OVERSCAN_PX = 400

    /** Per-line highlight caches for the two version panes, keyed by the stable DiffLine objects. */
    const paneHtmlCache: Record<'ours' | 'theirs', Map<DiffLine, string>> = { ours: new Map(), theirs: new Map() }

    // highlightLine is pure per (path, text) — caching keeps checkbox toggles cheap: only
    // genuinely new output lines get highlighted, the rest reuse the cached HTML string.
    // Looked up lazily per rendered row (virtualized) instead of rebuilding an O(n) array per toggle.
    // Declared above loadConflict so the immediate watcher can clear it without a TDZ crash.
    const outputHtmlCache = new Map<string, string>()

    async function loadConflict() {
        const f = props.file
        if (!f) return
        loading.value = true
        worktree.value = ''
        versions.value = null
        blocks.value = []
        currentBlock.value = -1
        manualOutput.value = null
        paneHtmlCache.ours.clear()
        paneHtmlCache.theirs.clear()
        outputHtmlCache.clear()
        try {
            const [content, vers] = await Promise.all([window.api.readConflictFile(f.path), window.api.conflictVersions(f.path)])
            if (props.file !== f) return
            versions.value = vers
            if (content === null) {
                // no working-tree file (e.g. delete/modify conflict) — nothing to merge here,
                // fall back to the regular diff view
                notify('No conflict markers found — opening diff view', 'info')
                repoStore.selectedConflict = null
                repoStore.selectedFile = { path: f.path, staged: false }
                return
            }
            worktree.value = content.replace(/\r\n/g, '\n')
            const parsed = parseConflictBlocks(worktree.value, repoStore.theirsLabel)
            annotateConflictMatches(parsed, versions.value?.ours ?? '', versions.value?.theirs ?? '')
            blocks.value = parsed
            currentBlock.value = parsed.length ? 0 : -1
        } catch (error) {
            notify(errorMessage(error), 'error')
        } finally {
            loading.value = false
        }
    }

    watch(() => props.file, loadConflict, { immediate: true })

    /** Header path split so the folder can be dimmed and the file name reads first. */
    const fileDir = computed(() => {
        const path = props.file?.path ?? ''
        return path.slice(0, path.lastIndexOf('/') + 1)
    })
    const fileName = computed(() => (props.file?.path ?? '').slice(fileDir.value.length))

    /** A block is unresolved until either side is picked (an empty side counts once its whole-side pick is set). */
    const unresolvedCount = computed(() => blocks.value.filter(block => !blockPicked(block)).length)
    /** Save allowed only when every block is picked (manual edit always allowed — output is typed directly). */
    const canSave = computed(() => manualOutput.value !== null || unresolvedCount.value === 0)
    const resolvedCount = computed(() => blocks.value.length - unresolvedCount.value)
    /** Why Save is still disabled — names the first open conflict so the user knows where to go. */
    const saveHint = computed(() => {
        const open = blocks.value.findIndex(block => !blockPicked(block))
        if (open < 0) return ''
        return unresolvedCount.value === 1 ? `Pick a side for conflict ${open + 1}` : `${unresolvedCount.value} conflicts still open`
    })
    const progressPct = computed(() => (blocks.value.length ? Math.round((resolvedCount.value / blocks.value.length) * 100) : 100))
    /** Header counter — always 1-based now that the first block is auto-selected on load. */
    const navLabel = computed(() => {
        if (!blocks.value.length) return '0 / 0'
        return `${currentBlock.value + 1} / ${blocks.value.length}`
    })
    const navTitle = computed(() => {
        if (!blocks.value.length) return 'No conflicts'
        return `Conflict ${currentBlock.value + 1} of ${blocks.value.length} — ${resolvedCount.value} resolved`
    })

    function sideLabel(side: Side): string {
        return side === 'ours' ? repoStore.oursLabel : repoStore.theirsLabel
    }

    function lineCount(n: number): string {
        return `${n} line${n === 1 ? '' : 's'}`
    }

    /** Every line of this side is taken (or, for an empty side, its whole-side pick is set). */
    function sideFull(side: Side, blockIndex: number): boolean {
        const block = blocks.value[blockIndex]
        if (!block) return false
        return block[side].length ? block[side].every((_, li) => linePicked(block, side, li)) : block.emptyPick[side]
    }

    function pickedCount(side: Side, blockIndex: number): number {
        const block = blocks.value[blockIndex]
        if (!block) return 0
        return block[side].filter((_, li) => linePicked(block, side, li)).length
    }

    /** Hunk-header "Use <side>": takes the whole side, or clears it once it is already fully taken. */
    function useSide(side: Side, blockIndex: number) {
        if (sideFull(side, blockIndex)) toggleSidePick(blocks.value[blockIndex], side)
        else takeSideOfBlock(blocks.value[blockIndex], side)
        setCurrent(blockIndex)
    }

    /** Hunk-header note for a side taken line by line ("1 of 2 picked"); empty when the side is all-or-nothing. */
    function partialNote(side: Side, blockIndex: number): string {
        const total = blocks.value[blockIndex]?.[side].length ?? 0
        const picked = pickedCount(side, blockIndex)
        return picked > 0 && picked < total ? `${picked} of ${total} picked` : ''
    }

    /** "Lines 11–13" in the ours file (theirs when ours has no lines here). */
    function blockRangeLabel(block: ConflictBlock): string {
        const side: Side = block.ours.length ? 'ours' : 'theirs'
        const from = block.matchIdx[side]
        const n = block[side].length
        if (from < 0 || !n) return 'No lines'
        return n === 1 ? `Line ${from + 1}` : `Lines ${from + 1}–${from + n}`
    }

    /** Right-hand navigator rows: where each conflict sits and which side(s) currently feed it. */
    const navItems = computed(() =>
        blocks.value.map((block, index) => {
            const choice = blockChoice(block)
            return {
                index,
                range: blockRangeLabel(block),
                sizes: `${block.ours.length} ↔ ${block.theirs.length} lines`,
                choice,
                chip: choice === 'ours' || choice === 'theirs' ? sideLabel(choice) : choice,
            }
        })
    )

    function jumpToBlock(blockIndex: number) {
        setCurrent(blockIndex)
        scrollToBlock(blockIndex)
    }

    const resultLines = computed(() => conflictOutputLines(worktree.value, blocks.value))
    const resultContent = computed(() => resultLines.value.map(line => line.text).join('\n'))

    function outputHtmlFor(idx: number): string {
        const row = outputDisplay.value[idx]
        if (!row || row.kind !== 'line') return ''
        const key = `${props.file?.path ?? ''}\u0000${row.text}`
        let html = outputHtmlCache.get(key)
        if (html === undefined) {
            html = highlightLine(row.text, props.file?.path ?? '')
            outputHtmlCache.set(key, html)
        }
        return html
    }

    // ---- manual output editing (GitKraken-style "type in the output box to fine-tune") ----

    function startManualEdit() {
        if (manualOutput.value === null) manualOutput.value = resultContent.value
    }

    async function discardManualEdit() {
        if (manualOutput.value === null) return
        const ok = await confirmDialog({
            title: 'Discard manual edits?',
            message: 'Your hand-edited Output is replaced by the result of your ours / theirs picks.',
            target: props.file ? { label: 'Output', rows: [{ icon: 'file', path: props.file.path, meta: 'conflicted' }] } : undefined,
            confirmLabel: 'Discard edits',
            cancelLabel: 'Keep editing',
            tone: 'warn',
            icon: 'edit',
            confirmIcon: 'reset',
        })
        if (ok) manualOutput.value = null
    }

    function toggleLine(side: Side, blockIndex: number, lineIndex: number) {
        toggleLinePick(blocks.value[blockIndex], side, lineIndex)
    }

    function isLinePicked(side: Side, blockIndex: number, lineIndex: number): boolean {
        return linePicked(blocks.value[blockIndex], side, lineIndex)
    }

    /** Force-take a whole side of one block (used by the output placeholder — never un-takes). */
    function takeBlockSide(side: Side, blockIndex: number) {
        takeSideOfBlock(blocks.value[blockIndex], side)
        setCurrent(blockIndex)
    }

    /** Take both sides of one block (ours lines first, then theirs — same order as the output). */
    function takeBoth(blockIndex: number) {
        takeBothSides(blocks.value[blockIndex])
        setCurrent(blockIndex)
    }

    /** True when this side is fully picked in every block (whole-file select-all state). */
    function allPickedFor(side: Side): boolean {
        return allSidesPicked(blocks.value, side)
    }

    /** Whole-file toggle: take every line of this side in every block (clear when already all taken). */
    function toggleAllPicks(side: Side) {
        toggleAllSidePicks(blocks.value, side)
    }

    async function saveResolved() {
        if (!props.file) return
        const path = props.file.path
        const content = manualOutput.value ?? resultContent.value
        try {
            await uiTransient.withBusy(async () => {
                await window.api.saveResolvedFile(path, content)
                await props.refresh?.()
            }, 'Resolving…')
            notify(`${path}: conflicts resolved`, 'success')
            // the overlay closes itself — the store watch clears selectedConflict once
            // the file no longer reports unmerged
        } catch (error) {
            notify(errorMessage(error), 'error')
        }
    }

    async function markResolved() {
        if (!props.file) return
        const path = props.file.path
        try {
            await uiTransient.withBusy(async () => {
                await window.api.markResolved([path])
                await props.refresh?.()
            }, 'Marking resolved…')
            notify(`${path}: marked resolved`, 'success')
        } catch (error) {
            notify(errorMessage(error), 'error')
        }
    }

    async function takeSide(side: 'ours' | 'theirs') {
        if (!props.file) return
        const path = props.file.path
        try {
            await uiTransient.withBusy(async () => {
                await window.api.conflictTakeSide(path, side)
                await props.refresh?.()
            }, 'Resolving…')
            notify(`${path}: kept ${side === 'ours' ? repoStore.oursLabel : repoStore.theirsLabel}`, 'success')
        } catch (error) {
            notify(errorMessage(error), 'error')
        }
    }

    // ---- 2 panes (ours | theirs) ----

    type Side = 'ours' | 'theirs'

    function toCtxLines(text: string | null): DiffLine[] {
        if (text === null) return []
        const lines = text.split('\n')
        if (lines.length && lines[lines.length - 1] === '') lines.pop()
        return lines.map((text, idx) => ({ type: 'ctx', oldNo: idx + 1, newNo: null, text: ` ${text}` }))
    }

    const paneLines = computed<Record<Side, DiffLine[]>>(() => ({
        ours: toCtxLines(versions.value?.ours ?? null),
        theirs: toCtxLines(versions.value?.theirs ?? null),
    }))

    /**
     * Per-line block metadata precomputed from block geometry (matchIdx + lengths). Deliberately never reads the per-line picks, so
     * toggling a checkbox does NOT re-run this — per-line template work stays O(1) instead of O(blocks).
     */
    const paneMeta = computed<Record<Side, { block: number[]; start: boolean[]; lineInBlock: number[]; prefix: Float64Array }>>(() => {
        const build = (side: Side, lines: DiffLine[]) => {
            const block = Array.from<number>({ length: lines.length }).fill(-1)
            const start = Array.from<boolean>({ length: lines.length }).fill(false)
            const lineInBlock = Array.from<number>({ length: lines.length }).fill(-1)
            for (let bi = 0; bi < blocks.value.length; bi++) {
                const b = blocks.value[bi]
                const from = b.matchIdx[side]
                if (from < 0 || !b[side].length) continue
                for (let i = from; i < from + b[side].length && i < block.length; i++) {
                    block[i] = bi
                    lineInBlock[i] = i - from
                }
                if (from < start.length) start[from] = true
            }
            // Row heights for virtualization: base line-height plus the hunk header on the first row of each block.
            const heights = new Float64Array(lines.length)
            for (let i = 0; i < lines.length; i++) heights[i] = CONFLICT_ROW_H + (start[i] ? BLOCK_BANNER_H : 0)
            return { block, start, lineInBlock, prefix: buildPrefix(heights) }
        }
        return { ours: build('ours', paneLines.value.ours), theirs: build('theirs', paneLines.value.theirs) }
    })

    const paneEls: Record<Side, HTMLElement | null> = { ours: null, theirs: null }
    const outputEl = ref<HTMLElement | null>(null)
    function setPaneRef(side: Side) {
        return (el: unknown) => {
            paneEls[side] = (el as HTMLElement | null) ?? null
        }
    }

    // ---- virtual windows (prefix offsets; rows have non-uniform heights on block edges) ----

    const paneScrollTop = ref<Record<Side, number>>({ ours: 0, theirs: 0 })
    const outputScrollTop = ref(0)
    const paneViewportH = ref(0)
    const outputViewportH = ref(0)

    /** Content offset of the rows inside a pane scroller: the sticky .pane-head sits above them. */
    function paneHeadOffset(el: HTMLElement): number {
        return el.querySelector<HTMLElement>('.pane-head')?.offsetHeight ?? 0
    }

    const oursWindow = computed(() => {
        const el = paneEls.ours
        const headH = el ? paneHeadOffset(el) : 0
        return windowFor(paneMeta.value.ours.prefix, paneScrollTop.value.ours - headH, paneViewportH.value, OVERSCAN_PX, 600)
    })
    const theirsWindow = computed(() => {
        const el = paneEls.theirs
        const headH = el ? paneHeadOffset(el) : 0
        return windowFor(paneMeta.value.theirs.prefix, paneScrollTop.value.theirs - headH, paneViewportH.value, OVERSCAN_PX, 600)
    })
    /**
     * Display rows for the output pane. Resolved blocks and common context render as code lines; fully unresolved blocks collapse their raw
     * `<<<<<<< / ======= / >>>>>>>` markers into a single placeholder card with quick-take actions (the underlying resultContent keeps the
     * raw markers so saving stays impossible until resolved).
     */
    const outputDisplay = computed(() => conflictDisplayRows(worktree.value, blocks.value))
    const outputPrefix = computed(() => {
        const heights = new Float64Array(outputDisplay.value.length)
        for (let r = 0; r < outputDisplay.value.length; r++)
            heights[r] = outputDisplay.value[r]!.kind === 'gap' ? OUTPUT_GAP_H : CONFLICT_ROW_H
        return buildPrefix(heights)
    })
    const outputWindow = computed(() => windowFor(outputPrefix.value, outputScrollTop.value, outputViewportH.value, OVERSCAN_PX, 400))
    const outputRows = computed(() =>
        outputDisplay.value
            .slice(outputWindow.value.start, outputWindow.value.end)
            .map((row, off) => ({ row, idx: outputWindow.value.start + off }))
    )

    function sliceRows(side: Side, win: { start: number; end: number; padTop: number; padBottom: number }) {
        const lines = paneLines.value[side]
        const rows: { line: DiffLine; idx: number }[] = []
        for (let i = win.start; i < win.end && i < lines.length; i++) rows.push({ line: lines[i]!, idx: i })
        return { rows, padTop: win.padTop, padBottom: win.padBottom }
    }

    // Sequential tokenizer state per pane line — lets the template highlight only visible lines.
    const lineStatesBySide = computed(() => ({
        ours: computeLineStates(paneLines.value.ours, props.file?.path ?? ''),
        theirs: computeLineStates(paneLines.value.theirs, props.file?.path ?? ''),
    }))

    function paneHtmlFor(side: Side, line: DiffLine, idx: number): string {
        const cache = paneHtmlCache[side]
        const cached = cache.get(line)
        if (cached !== undefined) return cached
        const html = highlightLineAt(line, lineStatesBySide.value[side].context(idx), (_line, highlight) => highlight(line.text.slice(1)))
        cache.set(line, html)
        return html
    }

    /** Keep the window-driving scroll refs in step with the actual DOM (clamps, programmatic scrolls). */
    function syncScrollState() {
        for (const side of Object.keys(paneEls) as Side[]) {
            const el = paneEls[side]
            if (el) paneScrollTop.value[side] = el.scrollTop
        }
        if (outputEl.value) outputScrollTop.value = outputEl.value.scrollTop
        const paneEl = paneEls.ours ?? paneEls.theirs
        paneViewportH.value = paneEl?.clientHeight ?? 0
        outputViewportH.value = outputEl.value?.clientHeight ?? 0
    }

    watch([paneLines, resultLines, () => ui.conflictOutputHeight, isFullscreen], () => nextTick(syncScrollState))

    const panes = computed(() => [
        {
            side: 'ours' as Side,
            title: 'OURS',
            label: repoStore.oursLabel,
            ...sliceRows('ours', oursWindow.value),
            meta: paneMeta.value.ours,
            exists: versions.value !== null && versions.value.ours !== null,
        },
        {
            side: 'theirs' as Side,
            title: 'THEIRS',
            label: repoStore.theirsLabel,
            ...sliceRows('theirs', theirsWindow.value),
            meta: paneMeta.value.theirs,
            exists: versions.value !== null && versions.value.theirs !== null,
        },
    ])

    let syncing = false

    /** Record a scroller's actual scrollTop so its virtual window follows (even programmatic scrolls). */
    function trackScroll(el: HTMLElement) {
        if (el === outputEl.value) {
            outputScrollTop.value = el.scrollTop
            return
        }
        for (const side of Object.keys(paneEls) as Side[]) {
            if (paneEls[side] === el) {
                paneScrollTop.value[side] = el.scrollTop
                return
            }
        }
    }

    /**
     * All three views scroll together (like GitKraken's merge tool). The output pane has a different line count than the top panes, so sync
     * is proportional (scroll ratio), not pixel-exact — for the two top panes (identical heights) the ratio still lands on the same
     * pixels.
     */
    function onPaneScroll(event: Event) {
        const source = event.target as HTMLElement
        trackScroll(source)
        if (syncing) return
        const sourceMax = source.scrollHeight - source.clientHeight
        if (sourceMax <= 0) return
        const ratio = source.scrollTop / sourceMax
        syncing = true
        const targets = [...(Object.keys(paneEls) as Side[]).map(side => paneEls[side]), outputEl.value]
        for (const el of targets) {
            if (!el || el === source) continue
            const targetMax = el.scrollHeight - el.clientHeight
            const top = targetMax > 0 ? ratio * targetMax : 0
            el.scrollTop = top
            trackScroll(el)
        }
        // horizontal scroll stays pixel-exact between the two top panes (same content shape)
        const sides = Object.keys(paneEls) as Side[]
        const sourceSide = sides.find(side => paneEls[side] === source)
        if (sourceSide) {
            const other = paneEls[sourceSide === 'ours' ? 'theirs' : 'ours']
            if (other && other.scrollLeft !== source.scrollLeft) other.scrollLeft = source.scrollLeft
        }
        requestAnimationFrame(() => {
            syncing = false
        })
    }

    function setCurrent(blockIndex: number) {
        currentBlock.value = blockIndex
    }

    function goToConflict(delta: number) {
        const count = blocks.value.length
        if (!count) return
        const from = currentBlock.value < 0 ? (delta > 0 ? -1 : 0) : currentBlock.value
        currentBlock.value = (((from + delta) % count) + count) % count
        scrollToBlock(currentBlock.value)
    }

    function scrollToBlock(blockIndex: number) {
        const block = blocks.value[blockIndex]
        if (!block) return
        // exact per-view positioning via prefix offsets — suppress scroll-sync feedback while doing it
        syncing = true
        for (const side of Object.keys(paneEls) as Side[]) {
            const el = paneEls[side]
            const start = block.matchIdx[side]
            if (!el) continue
            if (start < 0) {
                el.scrollTop = 0
                paneScrollTop.value[side] = 0
                continue
            }
            const prefix = paneMeta.value[side].prefix
            if (start >= prefix.length - 1) continue
            // the sticky .pane-head sits above the rows inside the scroller
            const top = Math.max(0, paneHeadOffset(el) + prefix[start]! - el.clientHeight / 3)
            el.scrollTop = top
            paneScrollTop.value[side] = top
        }
        const firstOut = outputDisplay.value.findIndex(row => row.block === blockIndex)
        const out = outputEl.value
        if (out && firstOut >= 0 && manualOutput.value === null && firstOut < outputPrefix.value.length - 1) {
            const top = Math.max(0, outputPrefix.value[firstOut]! - out.clientHeight / 3)
            out.scrollTop = top
            outputScrollTop.value = top
        }
        requestAnimationFrame(() => {
            syncing = false
        })
    }

    // ---- output pane resizing (height persists via ui store, like the other splitters) ----

    /** Column holding ours|theirs + Output — the output height is a percentage of it (the navigator sits beside it). */
    const conflictWorkEl = ref<HTMLElement | null>(null)

    function startOutputResize(event: MouseEvent) {
        event.preventDefault()
        beginPersistenceBurst()
        const startY = event.clientY
        const startPct = ui.conflictOutputHeight
        const containerH = conflictWorkEl.value?.clientHeight ?? 1
        const onMove = (moveEvent: MouseEvent) => {
            ui.conflictOutputHeight = Math.min(70, Math.max(15, startPct + ((startY - moveEvent.clientY) / containerH) * 100))
        }
        const onEnd = () => {
            document.body.style.cursor = ''
            document.body.style.userSelect = ''
            window.removeEventListener('mousemove', onMove)
            window.removeEventListener('mouseup', onEnd)
            endPersistenceBurst()
        }
        document.body.style.cursor = 'row-resize'
        document.body.style.userSelect = 'none'
        window.addEventListener('mousemove', onMove)
        window.addEventListener('mouseup', onEnd)
    }
</script>

<template>
    <div
        v-if="!file"
        class="diff-view empty"
        :class="{ fullscreen: isFullscreen }">
        <p>เลือกไฟล์ที่มี conflict เพื่อแก้ไข</p>
    </div>
    <div
        v-else
        class="diff-view conflict-view"
        :class="{ fullscreen: isFullscreen }">
        <div class="diff-header">
            <strong class="conflict-path"
                ><span class="dir">{{ fileDir }}</span>{{ fileName }}</strong
            >
            <span class="conflict-chip">Conflict</span>
            <span
                v-if="loading"
                class="muted"
                >loading…</span
            >
            <div class="diff-header-center">
                <div class="diff-nav">
                    <button
                        class="icon-btn"
                        :disabled="!blocks.length"
                        title="Previous conflict"
                        @click="goToConflict(-1)">
                        <i-lucide-arrow-up
                            width="15"
                            height="15" />
                    </button>
                    <span
                        class="chip diff-nav-counter"
                        :class="{ empty: !blocks.length }"
                        :title="navTitle"
                        >{{ navLabel }}</span
                    >
                    <button
                        class="icon-btn"
                        :disabled="!blocks.length"
                        title="Next conflict"
                        @click="goToConflict(1)">
                        <i-lucide-arrow-down
                            width="15"
                            height="15" />
                    </button>
                </div>
                <div
                    v-if="!loading && !blocks.length && versions && !versions.binary"
                    class="conflict-header">
                    <button
                        class="detail-action"
                        title="I resolved this file outside the app — stage it as resolved"
                        @click="markResolved()">
                        <i-lucide-check
                            width="12"
                            height="12" />
                        Mark resolved
                    </button>
                </div>
                <div class="segmented diff-header-actions">
                    <button
                        class="icon-btn"
                        :title="isFullscreen ? 'Exit fullscreen (Alt+Enter)' : 'Fullscreen (Alt+Enter)'"
                        @click="isFullscreen = !isFullscreen">
                        <i-lucide-minimize
                            v-if="isFullscreen"
                            width="15"
                            height="15" />
                        <i-lucide-maximize
                            v-else
                            width="15"
                            height="15" />
                    </button>
                    <button
                        class="icon-btn danger diff-close-btn"
                        title="Close conflict view"
                        @click="emit('close')">
                        <CloseXIcon />
                    </button>
                </div>
            </div>
        </div>

        <div
            class="diff-main conflict-main">
            <div
                v-if="loading"
                class="diff-loading">
                <div class="busy-card">
                    <ThinkSpinner suffix="Loading conflict…" />
                </div>
            </div>

            <div
                v-else-if="versions?.binary"
                class="conflict-binary">
                <p>Binary file conflict — content cannot be merged</p>
                <div class="conflict-block-actions">
                    <button
                        class="detail-action"
                        @click="takeSide('ours')">
                        Keep {{ repoStore.oursLabel }}
                    </button>
                    <button
                        class="detail-action"
                        @click="takeSide('theirs')">
                        Keep {{ repoStore.theirsLabel }}
                    </button>
                </div>
            </div>

            <div
                v-else-if="!blocks.length"
                class="conflict-binary">
                <p>No conflict markers in this file — it is still marked unmerged</p>
                <div class="conflict-block-actions">
                    <button
                        class="detail-action"
                        @click="takeSide('ours')">
                        Keep {{ repoStore.oursLabel }}
                    </button>
                    <button
                        class="detail-action"
                        @click="takeSide('theirs')">
                        Keep {{ repoStore.theirsLabel }}
                    </button>
                </div>
            </div>

            <template v-else>
                <div class="conflict-body">
                    <div
                        ref="conflictWorkEl"
                        class="conflict-work">
                        <div class="conflict-2pane">
                            <div
                                v-for="pane in panes"
                                :key="pane.side"
                                :ref="setPaneRef(pane.side)"
                                class="conflict-pane"
                                :class="[pane.side, { missing: !pane.exists }]"
                                @scroll.passive="onPaneScroll">
                                <div class="pane-head">
                                    <span class="pane-dot" />
                                    <span class="pane-title">{{ pane.title }}</span>
                                    <span
                                        class="pane-label"
                                        :title="pane.label"
                                        >{{ pane.label }}</span
                                    >
                                </div>
                                <div
                                    v-if="!pane.exists"
                                    class="pane-empty">
                                    (this side deleted the file)
                                </div>
                                <template v-else>
                                    <div
                                        class="diff-spacer"
                                        :style="{ height: `${pane.padTop}px` }" />
                                    <div
                                        v-for="row in pane.rows"
                                        :key="row.idx"
                                        class="diff-line ctx conflict-line"
                                        :class="{
                                            hl: pane.meta.block[row.idx] >= 0,
                                            current: pane.meta.block[row.idx] >= 0 && pane.meta.block[row.idx] === currentBlock,
                                            'blk-start': pane.meta.start[row.idx],
                                            picked:
                                                pane.meta.block[row.idx] >= 0 &&
                                                isLinePicked(pane.side, pane.meta.block[row.idx], pane.meta.lineInBlock[row.idx]),
                                            settled: pane.meta.block[row.idx] >= 0 && blockPicked(blocks[pane.meta.block[row.idx]]),
                                        }"
                                        @click="pane.meta.block[row.idx] >= 0 && setCurrent(pane.meta.block[row.idx])">
                                        <div
                                            v-if="pane.meta.start[row.idx]"
                                            class="conflict-hunk"
                                            :class="{ open: !blockPicked(blocks[pane.meta.block[row.idx]]) }">
                                            <i-lucide-check
                                                v-if="blockPicked(blocks[pane.meta.block[row.idx]])"
                                                class="hunk-done"
                                                width="12"
                                                height="12"
                                                aria-hidden="true" />
                                            <span
                                                v-else
                                                class="hunk-open-dot" />
                                            <span class="hunk-title"
                                                >Conflict {{ pane.meta.block[row.idx] + 1 }} ·
                                                {{ lineCount(blocks[pane.meta.block[row.idx]][pane.side].length) }}</span
                                            >
                                            <span
                                                v-if="partialNote(pane.side, pane.meta.block[row.idx])"
                                                class="hunk-note"
                                                >· {{ partialNote(pane.side, pane.meta.block[row.idx]) }}</span
                                            >
                                            <button
                                                class="hunk-use"
                                                :class="{ active: sideFull(pane.side, pane.meta.block[row.idx]) }"
                                                :title="`Use every ${pane.label} line of this conflict`"
                                                @click.stop="useSide(pane.side, pane.meta.block[row.idx])">
                                                <i-lucide-check
                                                    v-if="sideFull(pane.side, pane.meta.block[row.idx])"
                                                    width="11"
                                                    height="11"
                                                    aria-hidden="true" />
                                                {{ sideFull(pane.side, pane.meta.block[row.idx]) ? 'Using' : 'Use' }} {{ pane.label }}
                                            </button>
                                        </div>
                                        <span class="ln">{{ row.idx + 1 }}</span>
                                        <span class="ck">
                                            <button
                                                v-if="pane.meta.block[row.idx] >= 0"
                                                class="conflict-check"
                                                :class="{
                                                    picked: isLinePicked(pane.side, pane.meta.block[row.idx], pane.meta.lineInBlock[row.idx]),
                                                }"
                                                :title="`Include this ${pane.label} line in the output`"
                                                @click.stop="toggleLine(pane.side, pane.meta.block[row.idx], pane.meta.lineInBlock[row.idx])">
                                                <i-lucide-check
                                                    v-if="isLinePicked(pane.side, pane.meta.block[row.idx], pane.meta.lineInBlock[row.idx])"
                                                    width="10"
                                                    height="10" />
                                            </button>
                                        </span>
                                        <!-- eslint-disable-next-line vue/no-v-html -->
                                        <pre v-html="paneHtmlFor(pane.side, row.line, row.idx)" />
                                    </div>
                                    <div
                                        class="diff-spacer"
                                        :style="{ height: `${pane.padBottom}px` }" />
                                </template>
                            </div>
                        </div>

                        <div
                            class="conflict-splitter"
                            title="Drag to resize the output pane"
                            @mousedown="startOutputResize" />

                        <div
                            class="conflict-output"
                            :style="{ flexBasis: `${ui.conflictOutputHeight}%` }">
                            <div class="pane-head">
                                <span class="pane-dot" />
                                <span class="pane-title">OUTPUT</span>
                                <span
                                    v-if="manualOutput !== null"
                                    class="pane-label"
                                    >edited by hand — picks won't update this</span
                                >
                                <span
                                    v-else
                                    class="pane-label"
                                    >merged result · colour shows which side a line came from</span
                                >
                                <span
                                    class="conflict-chip"
                                    :class="{ ok: !unresolvedCount }">
                                    {{ unresolvedCount ? `${unresolvedCount} unresolved` : 'all picked' }}
                                </span>
                            </div>
                            <textarea
                                v-if="manualOutput !== null"
                                ref="outputEl"
                                v-model="manualOutput"
                                class="output-edit"
                                spellcheck="false"
                                @scroll.passive="onPaneScroll" />
                            <div
                                v-else
                                ref="outputEl"
                                class="output-body"
                                @scroll.passive="onPaneScroll">
                                <div
                                    class="diff-spacer"
                                    :style="{ height: `${outputWindow.padTop}px` }" />
                                <template
                                    v-for="row in outputRows"
                                    :key="row.idx">
                                    <div
                                        v-if="row.row.kind === 'gap'"
                                        class="out-gap"
                                        :class="{ 'out-current': row.row.block === currentBlock }"
                                        @click="setCurrent(row.row.block)">
                                        <div class="out-gap-card">
                                            <i-lucide-alert-triangle
                                                width="15"
                                                height="15"
                                                aria-hidden="true" />
                                            <span class="out-gap-text">
                                                <span class="out-gap-label">Conflict {{ row.row.block + 1 }} — pick a side</span>
                                                <span class="out-gap-sub">{{ row.row.oursN + row.row.theirsN }} lines hidden</span>
                                            </span>
                                            <span class="segmented out-gap-actions">
                                                <button
                                                    class="out-gap-btn ours"
                                                    :title="`Take every ${repoStore.oursLabel} line of conflict ${row.row.block + 1}`"
                                                    @click.stop="takeBlockSide('ours', row.row.block)">
                                                    {{ repoStore.oursLabel }}
                                                </button>
                                                <button
                                                    class="out-gap-btn"
                                                    title="Take both sides (ours first, then theirs)"
                                                    @click.stop="takeBoth(row.row.block)">
                                                    Both
                                                </button>
                                                <button
                                                    class="out-gap-btn theirs"
                                                    :title="`Take every ${repoStore.theirsLabel} line of conflict ${row.row.block + 1}`"
                                                    @click.stop="takeBlockSide('theirs', row.row.block)">
                                                    {{ repoStore.theirsLabel }}
                                                </button>
                                            </span>
                                        </div>
                                    </div>
                                    <div
                                        v-else
                                        class="diff-line ctx output-line"
                                        :class="[
                                            row.row.side ? `from-${row.row.side}` : '',
                                            { 'out-current': row.row.block >= 0 && row.row.block === currentBlock },
                                        ]">
                                        <span class="ln">{{ row.idx + 1 }}</span>
                                        <!-- eslint-disable-next-line vue/no-v-html -->
                                        <pre v-html="outputHtmlFor(row.idx)" />
                                    </div>
                                </template>
                                <div
                                    class="diff-spacer"
                                    :style="{ height: `${outputWindow.padBottom}px` }" />
                            </div>
                        </div>
                    </div>

                    <aside
                        class="conflict-nav"
                        aria-label="Conflicts in this file">
                        <div class="conflict-nav-head">
                            <div class="conflict-nav-title">
                                <span>Conflicts</span>
                                <span class="conflict-nav-count"
                                    ><b>{{ resolvedCount }}</b> of {{ blocks.length }} done</span
                                >
                            </div>
                            <div class="conflict-progress">
                                <div
                                    class="conflict-progress-fill"
                                    :style="{ width: `${progressPct}%` }" />
                            </div>
                        </div>
                        <div class="conflict-nav-list">
                            <button
                                v-for="item in navItems"
                                :key="item.index"
                                class="conflict-nav-item"
                                :class="{ current: item.index === currentBlock }"
                                :aria-current="item.index === currentBlock ? 'true' : undefined"
                                @click="jumpToBlock(item.index)">
                                <span
                                    class="conflict-nav-num"
                                    :class="{ open: item.choice === 'open' }"
                                    >{{ item.index + 1 }}</span
                                >
                                <span class="conflict-nav-text">
                                    <span class="conflict-nav-range">{{ item.range }}</span>
                                    <span class="conflict-nav-sizes">{{ item.sizes }}</span>
                                </span>
                                <span
                                    class="conflict-nav-chip"
                                    :class="item.choice"
                                    :title="item.chip"
                                    >{{ item.chip }}</span
                                >
                            </button>
                        </div>
                        <div class="conflict-nav-foot">
                            <span class="conflict-nav-label">Whole file</span>
                            <div class="conflict-nav-all">
                                <button
                                    class="conflict-take-all ours"
                                    :class="{ active: allPickedFor('ours') }"
                                    :title="`Take every ${repoStore.oursLabel} line of every conflict`"
                                    @click="toggleAllPicks('ours')">
                                    All {{ repoStore.oursLabel }}
                                </button>
                                <button
                                    class="conflict-take-all theirs"
                                    :class="{ active: allPickedFor('theirs') }"
                                    :title="`Take every ${repoStore.theirsLabel} line of every conflict`"
                                    @click="toggleAllPicks('theirs')">
                                    All {{ repoStore.theirsLabel }}
                                </button>
                            </div>
                        </div>
                    </aside>
                </div>

                <div class="conflict-footer">
                    <button
                        class="footer-btn footer-reset"
                        :disabled="manualOutput === null"
                        title="Discard manual edits — let the picks drive the output again"
                        @click="discardManualEdit()">
                        <i-lucide-rotate-ccw
                            width="12"
                            height="12" />
                        Reset
                    </button>
                    <button
                        class="footer-btn footer-edit"
                        :disabled="manualOutput !== null"
                        title="Edit the output by hand"
                        @click="startManualEdit()">
                        <i-lucide-pencil
                            width="12"
                            height="12" />
                        Edit manually
                    </button>
                    <span class="footer-spacer" />
                    <span
                        class="footer-count"
                        :title="`${resolvedCount} of ${blocks.length} conflicts resolved`"
                        ><b>{{ resolvedCount }}</b> of {{ blocks.length }} resolved</span
                    >
                    <span class="footer-spacer" />
                    <span
                        v-if="!canSave"
                        class="footer-hint"
                        >{{ saveHint }}</span
                    >
                    <button
                        class="footer-btn footer-save"
                        :disabled="!canSave"
                        @click="saveResolved()"
                        :title="canSave ? 'Write the resolved file and stage it' : 'Pick at least one side for every conflict'">
                        <i-lucide-save
                            width="12"
                            height="12" />
                        Save &amp; resolve
                    </button>
                </div>
            </template>
        </div>
    </div>
</template>
