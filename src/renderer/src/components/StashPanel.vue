<script setup lang="ts">
    import { errorMessage } from '@shared/errors'
    import { computed, inject, onMounted, ref, watch } from 'vue'
    import ILucideArchive from '~icons/lucide/archive'
    import ILucideChevronDown from '~icons/lucide/chevron-down'
    import ILucideChevronRight from '~icons/lucide/chevron-right'
    import ILucideTrash2 from '~icons/lucide/trash2'

    import { useRepoStore } from '../stores/repo'
    import { useUiStore } from '../stores/ui'
    import { useUiTransientStore, type ToastKind } from '../stores/uiTransient'
    import { confirmDialog } from '../utils/confirm'
    import { formatDateTime } from '../utils/format'
    import { handleListKeydown } from '../utils/listKeyboard'
    import { notifyUndoable } from '../utils/undo'
    import StashContextMenu, { type StashMenuState } from './StashContextMenu.vue'

    import type { StashEntry } from '@shared/types'

    const props = defineProps<{ repoPath: string; refresh: () => Promise<unknown>; filter?: string; height?: number | null }>()
    const notify = inject<(m: string, t?: ToastKind) => void>('notify', () => {})
    const uiTransient = useUiTransientStore()

    const stashes = ref<StashEntry[]>([])
    const ui = useUiStore()
    const repoStore = useRepoStore()
    const expanded = computed({
        get: () => ui.sidebarSections.stashes,
        set: value => {
            ui.sidebarSections.stashes = value
        },
    })
    const menu = ref<StashMenuState | null>(null)
    /** Pinned height handed down by Sidebar.vue (its drag handle owns the value) — null keeps the automatic flex layout. */
    const sectionStyle = computed(() =>
        props.height === null || props.height === undefined ? undefined : { height: `${props.height}px`, flex: '0 1 auto' }
    )

    const normalizeMessage = (value: string) => value.replace(/^On [^:]+: /, '').trim()

    const stashRows = computed(() =>
        stashes.value.map(stash => {
            const match = /^On ([^:]+): /.exec(stash.message)
            const branch = match ? match[1] : ''
            return {
                stash,
                text: stash.message.replace(/^On [^:]+: /, '').trim(),
                meta: branch ? `${formatDateTime(stash.date)} | branch: ${branch}` : formatDateTime(stash.date),
            }
        })
    )

    const filterActive = computed(() => !!props.filter?.trim())
    const filteredRows = computed(() => {
        const q = props.filter?.trim().toLowerCase()
        if (!q) return stashRows.value
        return stashRows.value.filter(row => row.text.toLowerCase().includes(q) || row.meta.toLowerCase().includes(q))
    })

    async function load() {
        try {
            stashes.value = await window.api.stashes()
        } catch {}
    }
    onMounted(load)
    watch(() => props.repoPath, load)
    watch(() => uiTransient.stashListTick, load)

    function toggleStash(stash: StashEntry) {
        if (repoStore.selectedStash?.hash === stash.hash) {
            repoStore.selectedStash = null
            return
        }
        repoStore.selectedCommit = null
        repoStore.selectedFile = null
        repoStore.selectedStash = stash
    }

    async function run(fn: () => Promise<unknown>, ok: string | null, busyLabel = 'Working…') {
        try {
            await uiTransient.withBusy(fn, busyLabel)
            await load()
            await props.refresh()
            if (ok) notify(ok, 'success')
            return true
        } catch (error) {
            notify(errorMessage(error))
            return false
        }
    }

    async function dropStash(stash: StashEntry) {
        const ok = await confirmDialog({
            title: 'Delete stash',
            message: 'The stash entry and its saved changes are dropped.',
            target: {
                label: 'Stash',
                rows: [{ icon: 'stash', text: normalizeMessage(stash.message), meta: `stash@{${stash.index}}` }],
            },
            note: 'undoable',
            confirmLabel: 'Delete',
            tone: 'danger',
            icon: 'stash',
            confirmIcon: 'delete',
        })
        if (!ok) return
        if (await run(() => window.api.dropStash(stash.index), null, 'Dropping stash…')) {
            repoStore.selectedStash = null
            void notifyUndoable(props.repoPath, 'Stash deleted')
        }
    }

    async function applyStash(stash: StashEntry, pop: boolean) {
        let conflicted = false
        const success = await run(
            async () => {
                conflicted = (await window.api.applyStash(stash.index, pop)).conflicted
            },
            null,
            pop ? 'Popping stash…' : 'Applying stash…'
        )
        if (!success) return
        repoStore.selectedStash = null
        if (!conflicted) notify(pop ? 'Stash popped' : 'Stash applied', 'success')
        // A conflicted pop keeps its entry — say so, or the user may drop the only copy of the changes.
        else if (pop) notify('Stash applied with conflicts — resolve them; the stash entry was kept', 'warning')
        else notify('Stash applied with conflicts — resolve them', 'warning')
    }
    function onApply(stash: StashEntry) {
        void applyStash(stash, false)
    }
    function onPop(stash: StashEntry) {
        void applyStash(stash, true)
    }
</script>

<template>
    <div
        class="sidebar-section stash-section"
        data-sidebar-section="stashes"
        :style="sectionStyle"
        :class="{ grow: expanded, collapsed: !expanded }">
        <div class="section-header">
            <button
                class="section-toggle"
                @click="expanded = !expanded">
                <i-lucide-chevron-down
                    v-if="expanded"
                    width="13"
                    height="13" />
                <i-lucide-chevron-right
                    v-else
                    width="13"
                    height="13" />
                <h3>STASHES <span class="section-count">{{ stashes.length }}</span></h3>
            </button>
        </div>
        <div
            v-if="expanded || filterActive"
            class="section-body"
            tabindex="0"
            role="listbox"
            aria-label="Stashes"
            @keydown="event => handleListKeydown(event, '.stash-row')">
            <div
                v-if="stashes.length === 0"
                class="sidebar-empty">
                No stashes
            </div>
            <div
                v-for="row in filteredRows"
                :key="`${row.stash.hash}-${row.stash.index}`"
                class="stash-row"
                tabindex="-1"
                role="option"
                :aria-selected="repoStore.selectedStash?.hash === row.stash.hash"
                :class="{ selected: repoStore.selectedStash?.hash === row.stash.hash }"
                @click="toggleStash(row.stash)"
                @contextmenu.prevent="menu = { x: $event.clientX, y: $event.clientY, stash: row.stash }">
                <i-lucide-archive
                    width="13"
                    height="13" />
                <div class="stash-copy">
                    <strong :title="row.stash.message">{{ row.text }}</strong>
                    <span>{{ row.meta }}</span>
                </div>
                <span class="row-actions">
                    <button
                        class="icon-btn danger"
                        title="Delete stash"
                        @click.stop="void dropStash(row.stash)">
                        <i-lucide-trash2
                            width="14"
                            height="14" />
                    </button>
                </span>
            </div>
        </div>
        <StashContextMenu
            :menu="menu"
            @close="menu = null"
            @apply="onApply"
            @pop="onPop"
            @drop="dropStash" />
    </div>
</template>
