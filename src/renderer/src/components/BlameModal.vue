<script setup lang="ts">
    import { errorMessage } from '@shared/errors'
    import { computed, inject, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, useTemplateRef, watch } from 'vue'
    import ILucideMaximize from '~icons/lucide/maximize'
    import ILucideMinimize from '~icons/lucide/minimize'

    import { useUiStore } from '../stores/ui'
    import { formatAge, formatDateTime } from '../utils/format'
    import { useModalA11y } from '../utils/modalA11y'
    import CloseXIcon from './CloseXIcon.vue'

    import type { BlameLine } from '@shared/types'

    const props = defineProps<{ file: string }>()
    const emit = defineEmits<{ (e: 'close'): void; (e: 'show-commit', hash: string): void }>()
    const notify = inject<(m: string, type?: 'success' | 'error') => void>('notify', () => {})
    const ui = useUiStore()
    const dialog = useTemplateRef<HTMLElement>('dialog')

    useModalA11y({
        active: () => true,
        container: dialog,
        onClose: () => emit('close'),
    })

    const isFullscreen = ref(false)

    /** Ctrl+wheel changes the code font size (plain wheel scrolls as usual). */
    function onCodeWheel(event: WheelEvent) {
        if (!event.ctrlKey) return
        event.preventDefault()
        ui.zoomCodeFontSize(event.deltaY < 0 ? 1 : -1)
    }

    // shallowRef + windowed rows: a blame has one entry per line of the file, so a large file was thousands of reactive proxies and
    // five DOM nodes per line. Rows never wrap (white-space: nowrap), so every row has the same measured height.
    const lines = shallowRef<BlameLine[]>([])
    const loading = ref(true)
    const body = useTemplateRef<HTMLElement>('body')
    const OVERSCAN_ROWS = 20
    const rowHeight = ref(18)
    const scrollTop = ref(0)
    const viewportH = ref(0)
    let resizeObserver: ResizeObserver | null = null

    const visibleRange = computed(() => {
        const start = Math.max(0, Math.floor(scrollTop.value / rowHeight.value) - OVERSCAN_ROWS)
        const end = Math.min(lines.value.length, Math.ceil((scrollTop.value + (viewportH.value || 800)) / rowHeight.value) + OVERSCAN_ROWS)
        return { start, end }
    })
    const visibleLines = computed(() =>
        lines.value.slice(visibleRange.value.start, visibleRange.value.end).map((line, offset) => {
            const index = visibleRange.value.start + offset
            return { line, blockStart: index === 0 || lines.value[index - 1].hash !== line.hash }
        })
    )
    const padTop = computed(() => visibleRange.value.start * rowHeight.value)
    const padBottom = computed(() => (lines.value.length - visibleRange.value.end) * rowHeight.value)

    function measure() {
        const el = body.value
        if (!el) return
        scrollTop.value = el.scrollTop
        viewportH.value = el.clientHeight
        const row = el.querySelector<HTMLElement>('.blame-line')
        if (row && row.offsetHeight > 0) rowHeight.value = row.offsetHeight
    }

    function onScroll() {
        if (body.value) scrollTop.value = body.value.scrollTop
        hideCard()
    }

    // The code font size changes the row height — re-measure once the new size has rendered.
    watch(
        () => ui.codeFontSize,
        () => nextTick(measure)
    )

    onMounted(async () => {
        if (body.value) {
            resizeObserver = new ResizeObserver(measure)
            resizeObserver.observe(body.value)
        }
        try {
            lines.value = await window.api.blame(props.file)
        } catch (error) {
            notify(errorMessage(error))
        } finally {
            loading.value = false
        }
        await nextTick()
        measure()
    })

    onBeforeUnmount(() => {
        resizeObserver?.disconnect()
        resizeObserver = null
        clearTimeout(cardTimer)
    })

    const UNCOMMITTED = /^0+$/
    const AUTHOR_TONES = ['var(--teal)', 'var(--orange)', 'var(--purple)', 'var(--green)', 'var(--pink)', 'var(--blue)']
    const HEAT_LEVELS = 4

    /** Commit → 0 (oldest) … 3 (newest), ranked by date among this file's commits; the newest is always 3 and the oldest 0. */
    const heatOf = computed(() => {
        const dates = new Map<string, number>()
        for (const line of lines.value) if (!dates.has(line.hash)) dates.set(line.hash, new Date(line.date).getTime() || 0)
        const ranked = [...dates.entries()].sort((a, b) => a[1] - b[1])
        const levels = new Map<string, number>()
        const lastRank = Math.max(1, ranked.length - 1)
        ranked.forEach(([hash], rank) => levels.set(hash, ranked.length === 1 ? HEAT_LEVELS - 1 : Math.round((rank / lastRank) * (HEAT_LEVELS - 1))))
        return levels
    })

    function isUncommitted(line: BlameLine): boolean {
        return UNCOMMITTED.test(line.hash)
    }

    function initials(name: string): string {
        const words = name.trim().split(/\s+/).filter(Boolean)
        return (words.length > 1 ? words[0][0] + words[1][0] : (words[0] ?? '?').slice(0, 2)).toUpperCase()
    }

    function authorTone(name: string): string {
        let hash = 0
        for (const char of name) hash = (hash * 31 + char.charCodeAt(0)) | 0
        return AUTHOR_TONES[Math.abs(hash) % AUTHOR_TONES.length]
    }

    // --- Hover card ---------------------------------------------------------------------------------------------------------
    // Hovering a gutter opens the commit card after a short delay; the card stays while the pointer is on the gutter or the card.
    const card = ref<{ line: BlameLine; top: number; left: number } | null>(null)
    let cardTimer: ReturnType<typeof setTimeout> | undefined
    const CARD_OPEN_MS = 350
    const CARD_CLOSE_MS = 150

    function onGutterEnter(line: BlameLine, event: MouseEvent) {
        clearTimeout(cardTimer)
        const target = event.currentTarget as HTMLElement
        cardTimer = setTimeout(() => {
            const host = dialog.value?.getBoundingClientRect()
            const row = target.getBoundingClientRect()
            if (!host) return
            const below = row.bottom - host.top + 4
            const fitsBelow = below + 150 < host.height
            card.value = { line, left: row.left - host.left + 12, top: fitsBelow ? below : row.top - host.top - 150 }
        }, CARD_OPEN_MS)
    }

    function onGutterLeave() {
        clearTimeout(cardTimer)
        cardTimer = setTimeout(hideCard, CARD_CLOSE_MS)
    }

    function keepCard() {
        clearTimeout(cardTimer)
    }

    function hideCard() {
        clearTimeout(cardTimer)
        card.value = null
    }

    async function copyHash(hash: string) {
        try {
            await navigator.clipboard.writeText(hash)
            notify(`Copied ${hash.slice(0, 7)}`, 'success')
        } catch (error) {
            notify(errorMessage(error), 'error')
        }
        hideCard()
    }

    function showInGraph(hash: string) {
        hideCard()
        emit('show-commit', hash)
    }
</script>

<template>
    <div
        ref="dialog"
        class="blame-view"
        :class="{ fullscreen: isFullscreen }"
        role="dialog"
        aria-modal="true"
        aria-labelledby="blame-title"
        tabindex="-1">
        <div class="diff-header">
            <strong id="blame-title">Blame</strong>
            <code
                class="history-file-chip"
                :title="file"
                >{{ file.split('/').pop() }}</code
            >
            <span
                v-if="loading"
                class="muted"
                >loading…</span
            >
            <div class="diff-header-center">
                <span
                    class="blame-legend"
                    aria-hidden="true">
                    older
                    <span class="blame-legend-dots">
                        <span
                            v-for="level in HEAT_LEVELS"
                            :key="level"
                            :class="`heat-${level - 1}`" />
                    </span>
                    newer
                </span>
                <div class="segmented diff-header-actions">
                    <button
                        class="icon-btn"
                        :title="isFullscreen ? 'Exit fullscreen' : 'Fullscreen'"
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
                        title="Close blame"
                        aria-label="Close blame"
                        @click="emit('close')">
                        <CloseXIcon />
                    </button>
                </div>
            </div>
        </div>
        <div
            ref="body"
            class="blame-body"
            :style="{ fontSize: ui.codeFontSize + 'px' }"
            title="Ctrl + scroll to change font size"
            @scroll="onScroll"
            @wheel="onCodeWheel">
            <div :style="{ height: padTop + 'px' }" />
            <div
                v-for="{ line, blockStart } in visibleLines"
                :key="line.lineNumber"
                class="blame-line"
                :class="{ 'block-start': blockStart }">
                <span
                    class="blame-heat"
                    :class="`heat-${heatOf.get(line.hash) ?? 0}`" />
                <span
                    class="blame-gutter"
                    @mouseenter="onGutterEnter(line, $event)"
                    @mouseleave="onGutterLeave">
                    <template v-if="blockStart">
                        <span
                            class="blame-initials"
                            :style="{ '--tone': isUncommitted(line) ? 'var(--text-muted)' : authorTone(line.author) }"
                            >{{ isUncommitted(line) ? '•' : initials(line.author) }}</span
                        >
                        <span class="blame-age">{{ isUncommitted(line) ? 'local' : formatAge(line.date) }}</span>
                    </template>
                </span>
                <span class="blame-ln">{{ line.lineNumber }}</span>
                <pre>{{ line.content }}</pre>
            </div>
            <div :style="{ height: padBottom + 'px' }" />
            <div
                v-if="!loading && lines.length === 0"
                class="sidebar-empty">
                Nothing to blame
            </div>
        </div>
        <div
            v-if="card"
            class="blame-card"
            :style="{ top: card.top + 'px', left: card.left + 'px' }"
            @mouseenter="keepCard"
            @mouseleave="onGutterLeave">
            <div class="blame-card-head">
                <span
                    class="blame-initials large"
                    :style="{ '--tone': isUncommitted(card.line) ? 'var(--text-muted)' : authorTone(card.line.author) }"
                    >{{ isUncommitted(card.line) ? '•' : initials(card.line.author) }}</span
                >
                <span class="blame-card-who">
                    <strong>{{ card.line.author }}</strong>
                    <span>{{ formatDateTime(card.line.date) }} · {{ formatAge(card.line.date) }}</span>
                </span>
                <code
                    v-if="!isUncommitted(card.line)"
                    class="blame-card-hash"
                    >{{ card.line.hash.slice(0, 7) }}</code
                >
            </div>
            <div class="blame-card-subject">
                {{ isUncommitted(card.line) ? 'Not committed yet' : card.line.summary || '(no subject)' }}
            </div>
            <div
                v-if="!isUncommitted(card.line)"
                class="blame-card-actions">
                <button
                    class="btn small"
                    @click="showInGraph(card.line.hash)">
                    Show in graph
                </button>
                <button
                    class="btn small"
                    @click="copyHash(card.line.hash)">
                    Copy hash
                </button>
            </div>
        </div>
    </div>
</template>
