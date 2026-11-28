<script setup lang="ts">
    import { useTemplateRef, computed, onBeforeUnmount, onMounted } from 'vue'
    import ILucideAlertTriangle from '~icons/lucide/alert-triangle'
    import ILucideCheck from '~icons/lucide/check'
    import ILucideCherry from '~icons/lucide/cherry'
    import ILucideFile from '~icons/lucide/file'
    import ILucideFileDiff from '~icons/lucide/file-diff'
    import ILucideGitMerge from '~icons/lucide/git-merge'
    import ILucideInfo from '~icons/lucide/info'
    import ILucideRotateCcw from '~icons/lucide/rotate-ccw'
    import ILucideTrash2 from '~icons/lucide/trash2'
    import ILucideZap from '~icons/lucide/zap'

    import { useConfirmStore } from '../stores/confirm'
    import { useModalA11y } from '../utils/modalA11y'
    import AppCheckbox from './AppCheckbox.vue'

    /** Files listed (conflicts or uncommitted changes) before the rest collapse into "+N more". */
    const MAX_LISTED_FILES = 5

    const confirmStore = useConfirmStore()
    const confirmBtn = useTemplateRef<HTMLButtonElement>('confirmBtn')
    const dialog = useTemplateRef<HTMLElement>('dialog')

    const conflict = computed(() => confirmStore.current?.status?.kind === 'warn')
    const forcePush = computed(() => confirmStore.current?.confirmIcon === 'force-push')
    const checked = computed({
        get: () => confirmStore.current?.checked ?? false,
        set: value => {
            if (confirmStore.current) confirmStore.current.checked = value
        },
    })

    const flow = computed(() => confirmStore.current?.flow)
    const cherryPick = computed(() => flow.value?.label === 'cherry-pick')
    /** Which lane diagram the flow card draws: a fast-forward, a merge commit, or a merge blocked by conflicts. */
    const flowShape = computed(() => {
        if (conflict.value) return 'blocked'
        return flow.value?.fastForward ? 'ff' : 'merge'
    })
    const conflictFiles = computed(() => confirmStore.current?.conflicts ?? [])
    const listedConflicts = computed(() => conflictFiles.value.slice(0, MAX_LISTED_FILES))
    const hiddenConflicts = computed(() => conflictFiles.value.length - listedConflicts.value.length)

    const changes = computed(() => confirmStore.current?.changes ?? [])
    const listedChanges = computed(() => changes.value.slice(0, MAX_LISTED_FILES))
    const hiddenChanges = computed(() => changes.value.length - listedChanges.value.length)

    /** Merge-style layout (icon header + sections) — merge/cherry-pick flows and the dirty-worktree block. */
    const rich = computed(() => !!flow.value || changes.value.length > 0)
    /** Orange header icon: a conflicting flow, or uncommitted changes in the way. */
    const warnTone = computed(() => conflict.value || changes.value.length > 0)

    /** "src/utils/" + "format.ts" — the folder is dimmed so the file name reads first. */
    function splitPath(path: string): { dir: string; name: string } {
        const cut = path.lastIndexOf('/') + 1
        return { dir: path.slice(0, cut), name: path.slice(cut) }
    }

    function onKey(event: KeyboardEvent) {
        if (!confirmStore.current || event.key !== 'Enter') return
        // Let the focused button handle its own Enter (Cancel must cancel, not confirm).
        if (event.target instanceof Element && event.target.closest('button')) return
        event.preventDefault()
        confirmStore.settle(true)
    }

    useModalA11y({
        active: () => !!confirmStore.current,
        container: dialog,
        initialFocus: confirmBtn,
        onClose: () => confirmStore.settle(false),
    })

    onMounted(() => document.addEventListener('keydown', onKey))
    onBeforeUnmount(() => document.removeEventListener('keydown', onKey))
</script>

<template>
    <div
        v-if="confirmStore.current"
        class="confirm-dialog-overlay">
        <div
            ref="dialog"
            class="confirm-dialog"
            :class="{ 'merge-dialog': rich }"
            role="dialog"
            aria-modal="true"
            aria-labelledby="confirm-dialog-title"
            aria-describedby="confirm-dialog-message"
            tabindex="-1">
            <template v-if="rich">
                <div
                    class="merge-dialog-header"
                    :class="{ conflict: warnTone }">
                    <span class="merge-dialog-icon">
                        <i-lucide-file-diff
                            v-if="!flow"
                            width="17"
                            height="17"
                            aria-hidden="true" />
                        <i-lucide-cherry
                            v-else-if="cherryPick"
                            width="17"
                            height="17"
                            aria-hidden="true" />
                        <i-lucide-git-merge
                            v-else
                            width="17"
                            height="17"
                            aria-hidden="true" />
                    </span>
                    <div class="merge-dialog-heading">
                        <strong
                            v-if="flow"
                            id="confirm-dialog-title">
                            {{ cherryPick ? 'Cherry-pick' : 'Merge' }}
                            <span class="merge-ref-name from">{{ flow.from }}</span>
                            {{ cherryPick ? 'onto' : 'into' }}
                            <span class="merge-ref-name to">{{ flow.to }}</span>
                        </strong>
                        <strong
                            v-else
                            id="confirm-dialog-title"
                            >{{ confirmStore.current.title ?? 'Confirm' }}</strong
                        >
                        <p id="confirm-dialog-message">{{ confirmStore.current.message }}</p>
                    </div>
                </div>

                <div
                    v-if="changes.length"
                    class="merge-dialog-section">
                    <div class="merge-section-head">
                        <span class="merge-section-label">Changed files</span>
                        <span class="merge-conflict-count">{{ changes.length }} file{{ changes.length === 1 ? '' : 's' }}</span>
                    </div>
                    <ul class="merge-conflict-list merge-change-list">
                        <li
                            v-for="file in listedChanges"
                            :key="file.path"
                            :title="file.path">
                            <span
                                class="badge"
                                :class="`b-${file.badge.toLowerCase()}`"
                                >{{ file.badge }}</span
                            >
                            <span class="merge-conflict-path"
                                ><span class="dir">{{ splitPath(file.path).dir }}</span>{{ splitPath(file.path).name }}</span
                            >
                        </li>
                        <li
                            v-if="hiddenChanges > 0"
                            class="more">
                            +{{ hiddenChanges }} more
                        </li>
                    </ul>
                </div>

                <div
                    v-if="flow"
                    class="merge-dialog-section merge-refs">
                    <svg
                        class="merge-lanes"
                        width="56"
                        height="64"
                        viewBox="0 0 56 64"
                        aria-hidden="true">
                        <path
                            class="lane-to"
                            d="M16 60V6" />
                        <template v-if="flowShape === 'ff'">
                            <path
                                class="lane-from"
                                d="M16 50C16 40 40 42 40 32V6" />
                            <circle
                                class="dot-to"
                                cx="16"
                                cy="50"
                                r="4" />
                            <circle
                                class="dot-from"
                                cx="40"
                                cy="30"
                                r="4" />
                            <circle
                                class="tip from"
                                cx="40"
                                cy="8"
                                r="5" />
                        </template>
                        <template v-else>
                            <path
                                class="lane-from"
                                d="M16 54C16 46 40 48 40 38V26" />
                            <path
                                class="lane-from"
                                :class="{ blocked: flowShape === 'blocked' }"
                                d="M40 26C40 18 16 18 16 10" />
                            <circle
                                class="dot-to"
                                cx="16"
                                cy="54"
                                r="4" />
                            <circle
                                class="dot-to"
                                cx="16"
                                cy="30"
                                r="4" />
                            <circle
                                class="dot-from"
                                cx="40"
                                cy="34"
                                r="4" />
                            <circle
                                class="tip"
                                :class="{ blocked: flowShape === 'blocked' }"
                                cx="16"
                                cy="8"
                                r="5" />
                        </template>
                    </svg>
                    <div class="merge-ref-rows">
                        <div class="merge-ref-row">
                            <span class="merge-ref-key">{{ cherryPick ? 'Pick' : 'From' }}</span>
                            <span class="merge-chip from">{{ flow.from }}</span>
                            <span
                                v-if="flow.commits !== undefined"
                                class="merge-ref-meta"
                                >{{ flow.commits }} commit{{ flow.commits === 1 ? '' : 's' }}</span
                            >
                        </div>
                        <div class="merge-ref-row">
                            <span class="merge-ref-key">{{ cherryPick ? 'Onto' : 'Into' }}</span>
                            <span class="merge-chip to">{{ flow.to }}</span>
                            <span
                                v-if="flow.toNote"
                                class="merge-ref-meta"
                                >{{ flow.toNote }}</span
                            >
                        </div>
                    </div>
                </div>

                <div
                    v-if="flow && confirmStore.current.status && conflictFiles.length"
                    class="merge-dialog-section">
                    <div class="merge-section-head">
                        <span class="merge-section-label">Conflicts</span>
                        <span class="merge-conflict-count">{{ confirmStore.current.status.text }}</span>
                    </div>
                    <ul class="merge-conflict-list">
                        <li
                            v-for="file in listedConflicts"
                            :key="file"
                            :title="file">
                            <i-lucide-file
                                width="13"
                                height="13"
                                aria-hidden="true" />
                            <span class="merge-conflict-path"
                                ><span class="dir">{{ splitPath(file).dir }}</span>{{ splitPath(file).name }}</span
                            >
                        </li>
                        <li
                            v-if="hiddenConflicts > 0"
                            class="more">
                            +{{ hiddenConflicts }} more
                        </li>
                    </ul>
                </div>
                <div
                    v-else-if="flow && confirmStore.current.status"
                    class="merge-dialog-section">
                    <span class="merge-section-label">Result</span>
                    <div
                        class="merge-result"
                        :class="[`merge-result-${confirmStore.current.status.kind}`, { ff: flowShape === 'ff' }]">
                        <i-lucide-zap
                            v-if="flowShape === 'ff' && confirmStore.current.status.kind === 'ok'"
                            width="16"
                            height="16"
                            aria-hidden="true" />
                        <i-lucide-check
                            v-else-if="confirmStore.current.status.kind === 'ok'"
                            width="16"
                            height="16"
                            aria-hidden="true" />
                        <i-lucide-alert-triangle
                            v-else-if="confirmStore.current.status.kind === 'warn'"
                            width="16"
                            height="16"
                            aria-hidden="true" />
                        <i-lucide-info
                            v-else
                            width="16"
                            height="16"
                            aria-hidden="true" />
                        <div>
                            <div class="merge-result-title">{{ confirmStore.current.status.text }}</div>
                            <div
                                v-if="confirmStore.current.status.detail"
                                class="merge-result-detail">
                                {{ confirmStore.current.status.detail }}
                            </div>
                        </div>
                    </div>
                </div>

                <div
                    v-if="confirmStore.current.checkOption"
                    class="merge-dialog-section">
                    <AppCheckbox
                        v-model="checked"
                        class="prompt-option">
                        {{ confirmStore.current.checkOption.label }}
                    </AppCheckbox>
                </div>

                <div class="confirm-dialog-actions merge-dialog-actions">
                    <span
                        v-if="confirmStore.current.footnote"
                        class="merge-dialog-footnote"
                        >{{ confirmStore.current.footnote }}</span
                    >
                    <button
                        class="btn"
                        @click="confirmStore.settle(false)">
                        Cancel
                    </button>
                    <button
                        ref="confirmBtn"
                        class="btn"
                        :class="conflict ? 'warn' : 'primary'"
                        @click="confirmStore.settle(true)">
                        {{ confirmStore.current.confirmLabel ?? 'Confirm' }}
                    </button>
                </div>
            </template>

            <template v-else>
                <div
                    class="confirm-dialog-header"
                    :class="{ orange: forcePush }">
                    <i-lucide-alert-triangle
                        v-if="confirmStore.current.danger"
                        width="17"
                        height="17"
                        aria-hidden="true" />
                    <strong id="confirm-dialog-title">{{ confirmStore.current.title ?? 'Confirm' }}</strong>
                </div>
                <div class="confirm-dialog-body">
                    <div
                        v-if="confirmStore.current.status"
                        class="confirm-status"
                        :class="`confirm-status-${confirmStore.current.status.kind}`">
                        <i-lucide-check
                            v-if="confirmStore.current.status.kind === 'ok'"
                            width="14"
                            height="14"
                            aria-hidden="true" />
                        <i-lucide-alert-triangle
                            v-else-if="confirmStore.current.status.kind === 'warn'"
                            width="14"
                            height="14"
                            aria-hidden="true" />
                        <i-lucide-info
                            v-else
                            width="14"
                            height="14"
                            aria-hidden="true" />
                        <span>{{ confirmStore.current.status.text }}</span>
                    </div>
                    <pre id="confirm-dialog-message">{{ confirmStore.current.message }}</pre>
                    <AppCheckbox
                        v-if="confirmStore.current.checkOption"
                        v-model="checked"
                        class="prompt-option">
                        {{ confirmStore.current.checkOption.label }}
                    </AppCheckbox>
                </div>
                <div class="confirm-dialog-actions">
                    <button
                        class="btn"
                        @click="confirmStore.settle(false)">
                        Cancel
                    </button>
                    <button
                        ref="confirmBtn"
                        class="btn"
                        :class="forcePush ? 'orange' : confirmStore.current.danger ? 'danger' : 'primary'"
                        @click="confirmStore.settle(true)">
                        <i-lucide-zap
                            v-if="confirmStore.current.confirmIcon === 'force-push'"
                            width="13"
                            height="13"
                            aria-hidden="true" />
                        <i-lucide-rotate-ccw
                            v-else-if="confirmStore.current.confirmIcon === 'reset'"
                            width="13"
                            height="13"
                            aria-hidden="true" />
                        <i-lucide-trash2
                            v-else-if="confirmStore.current.danger"
                            width="13"
                            height="13"
                            aria-hidden="true" />
                        {{ confirmStore.current.confirmLabel ?? 'Confirm' }}
                    </button>
                </div>
            </template>
        </div>
    </div>
</template>
