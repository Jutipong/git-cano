<script setup lang="ts">
    import { errorMessage } from '@shared/errors'
    import { computed, inject, onMounted, ref, shallowRef, useTemplateRef } from 'vue'
    import ILucideMaximize from '~icons/lucide/maximize'
    import ILucideMinimize from '~icons/lucide/minimize'

    import { useUiStore } from '../stores/ui'
    import { formatCommitDate } from '../utils/format'
    import { handleListKeydown } from '../utils/listKeyboard'
    import { useModalA11y } from '../utils/modalA11y'
    import CloseXIcon from './CloseXIcon.vue'

    import type { DiffLine, FileHistoryEntry } from '@shared/types'

    type DiffMode = 'commit' | 'worktree'

    interface Props {
        file: string
    }
    const props = defineProps<Props>()
    const emit = defineEmits<{ (e: 'close'): void }>()
    const notify = inject<(m: string) => void>('notify', () => {})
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

    const history = ref<FileHistoryEntry[]>([])
    const selectedHash = ref<string | null>(null)
    const mode = ref<DiffMode>('commit')
    // shallowRef: up to 20k diff lines, always replaced wholesale.
    const diffLines = shallowRef<DiffLine[]>([])
    let selectRequest = 0

    const fileName = computed(() => props.file.split('/').pop() ?? props.file)
    const selected = computed(() => history.value.find(commit => commit.hash === selectedHash.value) ?? null)
    /** The bar's scale: the largest change in the list fills it, so small edits still read as small. */
    const maxChange = computed(() => Math.max(1, ...history.value.map(commit => (commit.additions ?? 0) + (commit.deletions ?? 0))))

    onMounted(async () => {
        try {
            history.value = await window.api.fileHistory(props.file)
            if (history.value[0]) void select(history.value[0].hash)
        } catch (error) {
            notify(errorMessage(error))
        }
    })

    async function select(hash: string) {
        selectedHash.value = hash
        await loadDiff()
    }

    async function setMode(next: DiffMode) {
        if (mode.value === next) return
        mode.value = next
        await loadDiff()
    }

    async function loadDiff() {
        const hash = selectedHash.value
        if (!hash) return
        // A slower response for an earlier pick must not overwrite the diff of the commit now selected.
        const request = ++selectRequest
        try {
            const lines = mode.value === 'commit' ? await window.api.commitFileDiff(hash, props.file) : await window.api.fileDiffToWorktree(hash, props.file)
            if (request === selectRequest) diffLines.value = lines
        } catch {
            if (request === selectRequest) diffLines.value = []
        }
    }

    function barWidth(count: number | null): string {
        return `${((count ?? 0) / maxChange.value) * 100}%`
    }

    function lineNumber(line: DiffLine): number | string {
        return (line.type === 'del' ? line.oldNo : line.newNo) ?? ''
    }
</script>

<template>
    <div
        ref="dialog"
        class="history-view"
        :class="{ fullscreen: isFullscreen }"
        role="dialog"
        aria-modal="true"
        aria-labelledby="history-title"
        tabindex="-1">
        <div class="diff-header">
            <strong id="history-title">History of</strong>
            <code
                class="history-file-chip"
                :title="file"
                >{{ fileName }}</code
            >
            <span
                v-if="history.length"
                class="history-count-chip"
                >{{ history.length }} commits</span
            >
            <div class="diff-header-center">
                <div
                    class="segmented"
                    role="group"
                    aria-label="Compare">
                    <button
                        class="segmented-btn labeled"
                        :class="{ active: mode === 'commit' }"
                        :aria-pressed="mode === 'commit'"
                        title="What this commit changed"
                        @click="setMode('commit')">
                        This commit
                    </button>
                    <button
                        class="segmented-btn labeled"
                        :class="{ active: mode === 'worktree' }"
                        :aria-pressed="mode === 'worktree'"
                        title="From this commit to the working tree"
                        @click="setMode('worktree')">
                        vs working tree
                    </button>
                </div>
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
                        title="Close history"
                        aria-label="Close history"
                        @click="emit('close')">
                        <CloseXIcon />
                    </button>
                </div>
            </div>
        </div>
        <div class="history-body">
            <div
                class="history-list"
                tabindex="0"
                role="listbox"
                aria-label="File history"
                @keydown="event => handleListKeydown(event, '.history-row')">
                <div
                    v-for="(commit, index) in history"
                    :key="commit.hash"
                    class="history-row"
                    tabindex="-1"
                    role="option"
                    :aria-selected="selectedHash === commit.hash"
                    :class="{ selected: selectedHash === commit.hash, first: index === 0, last: index === history.length - 1 }"
                    @click="select(commit.hash)">
                    <span class="history-rail">
                        <span class="history-node" />
                    </span>
                    <span class="history-card">
                        <span
                            class="history-subject"
                            :title="commit.subject"
                            >{{ commit.subject }}</span
                        >
                        <span class="history-meta">
                            <span class="history-meta-text">{{ commit.author }} · {{ formatCommitDate(commit.date) }}</span>
                            <template v-if="commit.additions !== null">
                                <span class="history-add">+{{ commit.additions }}</span>
                                <span class="history-del">−{{ commit.deletions }}</span>
                                <span
                                    class="history-bar"
                                    aria-hidden="true">
                                    <span
                                        class="history-bar-add"
                                        :style="{ width: barWidth(commit.additions) }" />
                                    <span
                                        class="history-bar-del"
                                        :style="{ width: barWidth(commit.deletions) }" />
                                </span>
                            </template>
                            <span
                                v-else
                                class="history-binary"
                                >binary</span
                            >
                        </span>
                    </span>
                </div>
                <div
                    v-if="history.length === 0"
                    class="sidebar-empty">
                    No commits touch this file
                </div>
            </div>
            <div class="history-diff-pane">
                <div
                    v-if="selected"
                    class="history-diff-head">
                    <code>{{ selected.shortHash }}</code>
                    <span class="history-diff-scope">{{ mode === 'commit' ? 'this commit' : 'to working tree' }}</span>
                </div>
                <div
                    class="history-diff"
                    :style="{ fontSize: ui.codeFontSize + 'px' }"
                    title="Ctrl + scroll to change font size"
                    @wheel="onCodeWheel">
                    <div
                        v-for="(line, index) in diffLines"
                        :key="index"
                        class="history-diff-line"
                        :class="{ 'hd-add': line.type === 'add', 'hd-del': line.type === 'del', 'hd-hunk': line.type === 'hunk' || line.type === 'meta' }">
                        <span class="history-ln">{{ line.type === 'hunk' || line.type === 'meta' ? '' : lineNumber(line) }}</span>
                        <pre>{{ line.text }}</pre>
                    </div>
                    <div
                        v-if="diffLines.length === 0"
                        class="sidebar-empty">
                        {{ selected ? (mode === 'worktree' ? 'No changes since this commit' : 'No changes to show') : 'Select a commit' }}
                    </div>
                </div>
            </div>
        </div>
    </div>
</template>
