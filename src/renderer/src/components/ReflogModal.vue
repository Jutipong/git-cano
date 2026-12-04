<script setup lang="ts">
    import { errorMessage } from '@shared/errors'
    import { computed, onMounted, ref, useTemplateRef, type Component } from 'vue'
    import ILucideArrowLeftRight from '~icons/lucide/arrow-left-right'
    import ILucideCherry from '~icons/lucide/cherry'
    import ILucideCircleDot from '~icons/lucide/circle-dot'
    import ILucideGitBranch from '~icons/lucide/git-branch'
    import ILucideGitCommitHorizontal from '~icons/lucide/git-commit-horizontal'
    import ILucideGitCompareArrows from '~icons/lucide/git-compare-arrows'
    import ILucideGitMerge from '~icons/lucide/git-merge'
    import ILucideHistory from '~icons/lucide/history'
    import ILucideRotateCcw from '~icons/lucide/rotate-ccw'
    import ILucideTriangleAlert from '~icons/lucide/triangle-alert'

    import { useRepoStore } from '../stores/repo'
    import { useUiTransientStore } from '../stores/uiTransient'
    import { confirmDialog } from '../utils/confirm'
    import { formatCommitDate } from '../utils/format'
    import { handleListKeydown } from '../utils/listKeyboard'
    import { useModalA11y } from '../utils/modalA11y'
    import { notifyUndoable } from '../utils/undo'
    import CloseXIcon from './CloseXIcon.vue'

    import type { ReflogEntry } from '@shared/types'

    type ActionKind = 'commit' | 'reset' | 'checkout' | 'rebase' | 'merge' | 'cherry' | 'branch' | 'other'
    type ReflogFilter = 'all' | 'commits' | 'checkouts' | 'rewrites'

    const emit = defineEmits<{ (e: 'close'): void }>()
    const repoStore = useRepoStore()
    const dialog = useTemplateRef<HTMLElement>('dialog')

    useModalA11y({
        active: () => true,
        container: dialog,
        onClose: () => emit('close'),
    })

    const FILTERS: { value: ReflogFilter; label: string }[] = [
        { value: 'all', label: 'All' },
        { value: 'commits', label: 'Commits' },
        { value: 'checkouts', label: 'Checkouts' },
        { value: 'rewrites', label: 'Resets & rebases' },
    ]
    const FILTER_KINDS: Record<Exclude<ReflogFilter, 'all'>, ActionKind[]> = {
        commits: ['commit', 'cherry'],
        checkouts: ['checkout'],
        rewrites: ['reset', 'rebase'],
    }
    const KIND_ICONS: Record<ActionKind, Component> = {
        commit: ILucideGitCommitHorizontal,
        reset: ILucideRotateCcw,
        checkout: ILucideArrowLeftRight,
        rebase: ILucideGitCompareArrows,
        merge: ILucideGitMerge,
        cherry: ILucideCherry,
        branch: ILucideGitBranch,
        other: ILucideCircleDot,
    }

    const entries = ref<ReflogEntry[]>([])
    const loading = ref(true)
    const error = ref('')
    const busyIndex = ref<number | null>(null)
    const filter = ref<ReflogFilter>('all')

    const dirty = computed(() => (repoStore.repo?.files.length ?? 0) > 0)
    const visibleEntries = computed(() => {
        if (filter.value === 'all') return entries.value
        const kinds = FILTER_KINDS[filter.value]
        return entries.value.filter(entry => kinds.includes(actionKind(entry.action)))
    })

    /** Rows bucketed by local day so long reflogs stay scannable. */
    const groups = computed(() => {
        const out: { key: string; label: string; entries: ReflogEntry[] }[] = []
        for (const entry of visibleEntries.value) {
            const key = dayKey(entry.date)
            const last = out.at(-1)
            if (last && last.key === key) last.entries.push(entry)
            else out.push({ key, label: dayLabel(entry.date), entries: [entry] })
        }
        return out
    })

    function dayKey(iso: string): string {
        const date = new Date(iso)
        if (Number.isNaN(date.getTime())) return iso
        return `${date.getFullYear()}-${date.getMonth()}-${date.getDate()}`
    }

    function dayLabel(iso: string): string {
        const date = new Date(iso)
        if (Number.isNaN(date.getTime())) return iso
        const midnight = (value: Date) => new Date(value.getFullYear(), value.getMonth(), value.getDate()).getTime()
        const daysAgo = Math.round((midnight(new Date()) - midnight(date)) / 86_400_000)
        if (daysAgo === 0) return 'Today'
        if (daysAgo === 1) return 'Yesterday'
        if (daysAgo > 1 && daysAgo < 7) return date.toLocaleDateString(undefined, { weekday: 'long' })
        return date.toLocaleDateString(undefined, { day: '2-digit', month: 'short', year: 'numeric' })
    }

    onMounted(async () => {
        try {
            entries.value = await window.api.reflog(200)
        } catch (err) {
            error.value = errorMessage(err)
        } finally {
            loading.value = false
        }
    })
    function activateReflogRow(row: HTMLElement): void {
        row.querySelector<HTMLButtonElement>('.reflog-restore:not([disabled])')?.click()
    }

    function actionLabel(action: string): string {
        return action.replace(/:$/, '').trim() || 'update'
    }

    /** Reflog action → icon chip colour and filter group. */
    function actionKind(action: string): ActionKind {
        const value = action.toLowerCase()
        if (value.includes('commit')) return 'commit'
        if (value.includes('reset')) return 'reset'
        if (value.includes('checkout')) return 'checkout'
        if (value.includes('rebase')) return 'rebase'
        if (value.includes('merge')) return 'merge'
        if (value.includes('cherry-pick') || value.includes('revert')) return 'cherry'
        if (value.includes('branch') || value.includes('clone') || value.includes('pull')) return 'branch'
        return 'other'
    }

    async function restore(entry: ReflogEntry) {
        if (busyIndex.value !== null || dirty.value) return
        const ok = await confirmDialog({
            title: 'Restore from reflog',
            message: 'Moves the branch back. The current tip is kept in the reflog.',
            target: {
                label: 'Move',
                rows: [
                    {
                        ref: { name: repoStore.repo?.branch ?? 'HEAD', kind: 'branch' },
                        to: { name: entry.shortHash, kind: 'hash' },
                        meta: entry.selector,
                    },
                ],
            },
            note: 'undoable',
            confirmLabel: 'Restore',
            icon: 'reflog',
        })
        if (!ok) return
        busyIndex.value = entry.index
        error.value = ''
        try {
            await useUiTransientStore().withBusy(() => window.api.restoreReflog(entry.hash), `Restoring ${entry.shortHash}…`)
            await repoStore.refresh()
            entries.value = await window.api.reflog(200)
            await notifyUndoable(repoStore.repo?.path, `Restored to ${entry.shortHash}`)
        } catch (err) {
            error.value = errorMessage(err)
        } finally {
            busyIndex.value = null
        }
    }
</script>

<template>
    <div class="confirm-dialog-overlay">
        <div
            ref="dialog"
            class="confirm-dialog reflog-modal"
            role="dialog"
            aria-modal="true"
            aria-labelledby="reflog-modal-title"
            tabindex="-1">
            <div class="merge-dialog-header">
                <span class="merge-dialog-icon">
                    <i-lucide-history
                        width="16"
                        height="16"
                        aria-hidden="true" />
                </span>
                <div class="merge-dialog-heading">
                    <strong id="reflog-modal-title">Reflog</strong>
                    <p>Where HEAD has been — restore any point, undoable</p>
                </div>
                <button
                    class="icon-btn danger commit-close-btn"
                    title="Close"
                    aria-label="Close"
                    tabindex="-1"
                    @click="emit('close')">
                    <CloseXIcon />
                </button>
            </div>

            <div class="reflog-toolbar">
                <div
                    class="segmented reflog-filter"
                    role="group"
                    aria-label="Filter reflog">
                    <button
                        v-for="option in FILTERS"
                        :key="option.value"
                        class="segmented-btn labeled"
                        :class="{ active: filter === option.value }"
                        :aria-pressed="filter === option.value"
                        @click="filter = option.value">
                        {{ option.label }}
                    </button>
                </div>
            </div>

            <div
                v-if="dirty"
                class="reflog-warn">
                <i-lucide-triangle-alert
                    width="13"
                    height="13"
                    aria-hidden="true" />
                Commit or stash your changes first — restoring moves the branch and rewrites the worktree
            </div>

            <div
                v-if="loading"
                class="rebase-loading">
                Loading reflog…
            </div>
            <div
                v-else-if="error && !entries.length"
                class="rebase-error">
                {{ error }}
            </div>
            <div
                v-else-if="!visibleEntries.length"
                class="rebase-loading">
                {{ entries.length ? 'No entries of this kind' : 'No reflog entries' }}
            </div>

            <div
                v-else
                class="reflog-list"
                tabindex="0"
                role="listbox"
                aria-label="Reflog entries"
                @keydown="event => handleListKeydown(event, '.reflog-row', { onActivate: activateReflogRow })">
                <template
                    v-for="group in groups"
                    :key="group.key">
                    <div class="reflog-day">{{ group.label }}</div>
                    <div
                        v-for="entry in group.entries"
                        :key="entry.selector"
                        class="reflog-row"
                        tabindex="-1"
                        role="option"
                        :class="[`k-${actionKind(entry.action)}`, { current: entry.index === 0 }]">
                        <span class="reflog-chip">
                            <component
                                :is="KIND_ICONS[actionKind(entry.action)]"
                                width="12"
                                height="12"
                                aria-hidden="true" />
                        </span>
                        <span class="reflog-text">
                            <span class="reflog-action">{{ actionLabel(entry.action) }}</span>
                            <span
                                class="reflog-message"
                                :title="entry.message"
                                >{{ entry.message || '—' }}</span
                            >
                        </span>
                        <code
                            class="rebase-hash"
                            :title="entry.selector"
                            >{{ entry.shortHash }}</code
                        >
                        <span
                            class="reflog-time"
                            :title="entry.date"
                            >{{ formatCommitDate(entry.date) }}</span
                        >
                        <span
                            v-if="entry.index === 0"
                            class="reflog-current">
                            current
                        </span>
                        <button
                            v-else
                            class="btn primary reflog-restore"
                            :disabled="dirty || busyIndex !== null"
                            @click="restore(entry)">
                            <i-lucide-rotate-ccw
                                width="11"
                                height="11"
                                aria-hidden="true" />
                            {{ busyIndex === entry.index ? 'Restoring…' : 'Restore' }}
                        </button>
                    </div>
                </template>
            </div>

            <div
                v-if="error && entries.length"
                class="rebase-error reflog-error">
                {{ error }}
            </div>
        </div>
    </div>
</template>
