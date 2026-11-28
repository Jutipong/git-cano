<script setup lang="ts">
    import { useTemplateRef, computed, onBeforeUnmount, onMounted, type Component } from 'vue'
    import ILucideAlertTriangle from '~icons/lucide/alert-triangle'
    import ILucideArchive from '~icons/lucide/archive'
    import ILucideArrowRight from '~icons/lucide/arrow-right'
    import ILucideCheck from '~icons/lucide/check'
    import ILucideCherry from '~icons/lucide/cherry'
    import ILucideCircleSlash from '~icons/lucide/circle-slash'
    import ILucideCloud from '~icons/lucide/cloud'
    import ILucideCloudUpload from '~icons/lucide/cloud-upload'
    import ILucideFile from '~icons/lucide/file'
    import ILucideFileDiff from '~icons/lucide/file-diff'
    import ILucideFolder from '~icons/lucide/folder'
    import ILucideFolderPlus from '~icons/lucide/folder-plus'
    import ILucideGitBranch from '~icons/lucide/git-branch'
    import ILucideGitCommitHorizontal from '~icons/lucide/git-commit-horizontal'
    import ILucideGitMerge from '~icons/lucide/git-merge'
    import ILucideHistory from '~icons/lucide/history'
    import ILucideInfo from '~icons/lucide/info'
    import ILucideKeyRound from '~icons/lucide/key-round'
    import ILucideLayers from '~icons/lucide/layers'
    import ILucideOctagonX from '~icons/lucide/octagon-x'
    import ILucidePenLine from '~icons/lucide/pen-line'
    import ILucideRotateCcw from '~icons/lucide/rotate-ccw'
    import ILucideSquareTerminal from '~icons/lucide/square-terminal'
    import ILucideTag from '~icons/lucide/tag'
    import ILucideTrash2 from '~icons/lucide/trash2'
    import ILucideUndo2 from '~icons/lucide/undo-2'
    import ILucideX from '~icons/lucide/x'
    import ILucideZap from '~icons/lucide/zap'

    import { useConfirmStore, type ConfirmIcon, type ConfirmOptions } from '../stores/confirm'
    import { useModalA11y } from '../utils/modalA11y'
    import AppCheckbox from './AppCheckbox.vue'
    import CloseXIcon from './CloseXIcon.vue'

    /** Files listed (conflicts or uncommitted changes) before the rest collapse into "+N more". */
    const MAX_LISTED_FILES = 5

    const ICONS: Record<ConfirmIcon, Component> = {
        delete: ILucideTrash2,
        reset: ILucideRotateCcw,
        'force-push': ILucideZap,
        revert: ILucideUndo2,
        reflog: ILucideHistory,
        push: ILucideCloudUpload,
        stash: ILucideArchive,
        workspace: ILucideLayers,
        key: ILucideKeyRound,
        terminal: ILucideSquareTerminal,
        kill: ILucideOctagonX,
        close: ILucideX,
        init: ILucideFolderPlus,
        edit: ILucidePenLine,
        branch: ILucideGitBranch,
        remote: ILucideCloud,
        tag: ILucideTag,
        commit: ILucideGitCommitHorizontal,
        file: ILucideFile,
        folder: ILucideFolder,
    }

    type ConfirmNote = NonNullable<ConfirmOptions['note']>
    type EffectKind = NonNullable<ConfirmOptions['effects']>[number]['kind']

    const NOTES: Record<ConfirmNote, { text: string; icon: Component }> = {
        irreversible: { text: 'Cannot be undone', icon: ILucideCircleSlash },
        undoable: { text: 'Undo from the toast', icon: ILucideUndo2 },
        'disk-safe': { text: 'Nothing on disk changes', icon: ILucideCheck },
    }

    const EFFECT_ICONS: Record<EffectKind, Component> = {
        lost: ILucideX,
        warn: ILucideAlertTriangle,
        kept: ILucideCheck,
    }

    const confirmStore = useConfirmStore()
    const confirmBtn = useTemplateRef<HTMLButtonElement>('confirmBtn')
    const dialog = useTemplateRef<HTMLElement>('dialog')

    const conflict = computed(() => confirmStore.current?.status?.kind === 'warn')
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

    const headerIcon = computed<Component>(() => {
        if (cherryPick.value) return ILucideCherry
        if (flow.value) return ILucideGitMerge
        if (changes.value.length) return ILucideFileDiff
        const icon = confirmStore.current?.icon
        return icon ? ICONS[icon] : ILucideInfo
    })
    /** Header tile colour: orange for a conflicting flow, changes in the way or a `warn` confirm; red for `danger`. */
    const headerTone = computed(() => {
        const tone = confirmStore.current?.tone
        if (conflict.value || changes.value.length > 0 || tone === 'warn') return 'warn'
        if (tone === 'danger') return 'danger'
        return ''
    })
    const confirmClass = computed(() => {
        const tone = confirmStore.current?.tone
        if (conflict.value) return 'warn'
        if (tone === 'danger') return 'danger'
        if (tone === 'warn') return 'orange'
        return 'primary'
    })

    /** "src/utils/" + "format.ts" — the folder is dimmed so the file name reads first. Windows folders split too. */
    function splitPath(path: string): { dir: string; name: string } {
        const cut = Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\')) + 1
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
            class="confirm-dialog merge-dialog"
            role="dialog"
            aria-modal="true"
            aria-labelledby="confirm-dialog-title"
            aria-describedby="confirm-dialog-message"
            tabindex="-1">
            <div
                class="merge-dialog-header"
                :class="headerTone">
                <span class="merge-dialog-icon">
                    <component
                        :is="headerIcon"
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
                <!-- Esc already closes; keeping ✕ out of the Tab order leaves Cancel / Confirm as the only stops -->
                <button
                    class="icon-btn danger commit-close-btn"
                    tabindex="-1"
                    title="Close (Esc)"
                    aria-label="Close"
                    @click="confirmStore.settle(false)">
                    <CloseXIcon />
                </button>
            </div>

            <div
                v-if="confirmStore.current.target"
                class="merge-dialog-section">
                <span class="merge-section-label">{{ confirmStore.current.target.label }}</span>
                <div class="confirm-target-rows">
                    <div
                        v-for="(row, index) in confirmStore.current.target.rows"
                        :key="index"
                        class="confirm-target-row"
                        :title="row.path">
                        <component
                            :is="ICONS[row.icon]"
                            v-if="row.icon"
                            class="confirm-target-icon"
                            width="14"
                            height="14"
                            aria-hidden="true" />
                        <span
                            v-if="row.ref"
                            class="confirm-ref"
                            :class="row.ref.kind"
                            >{{ row.ref.name }}</span
                        >
                        <template v-if="row.to">
                            <i-lucide-arrow-right
                                class="confirm-target-arrow"
                                width="13"
                                height="13"
                                aria-hidden="true" />
                            <span
                                v-if="row.to.kind === 'hash'"
                                class="confirm-hash"
                                >{{ row.to.name }}</span
                            >
                            <span
                                v-else
                                class="confirm-ref"
                                :class="row.to.kind"
                                >{{ row.to.name }}</span
                            >
                        </template>
                        <span
                            v-if="row.hash"
                            class="confirm-hash"
                            >{{ row.hash }}</span
                        >
                        <span
                            v-if="row.text"
                            class="confirm-target-text"
                            >{{ row.text }}</span
                        >
                        <span
                            v-if="row.path"
                            class="confirm-target-path"
                            ><span class="dir">{{ splitPath(row.path).dir }}</span>{{ splitPath(row.path).name }}</span
                        >
                        <span
                            v-if="row.meta"
                            class="confirm-target-meta"
                            >{{ row.meta }}</span
                        >
                    </div>
                </div>
            </div>

            <div
                v-if="confirmStore.current.effects?.length"
                class="merge-dialog-section">
                <ul class="confirm-effects">
                    <li
                        v-for="effect in confirmStore.current.effects"
                        :key="effect.text"
                        :class="effect.kind">
                        <component
                            :is="EFFECT_ICONS[effect.kind]"
                            width="12"
                            height="12"
                            aria-hidden="true" />
                        {{ effect.text }}
                    </li>
                </ul>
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
                <span
                    v-else-if="confirmStore.current.note"
                    class="merge-dialog-footnote confirm-note"
                    :class="confirmStore.current.note">
                    <component
                        :is="NOTES[confirmStore.current.note].icon"
                        width="12"
                        height="12"
                        aria-hidden="true" />
                    {{ NOTES[confirmStore.current.note].text }}
                </span>
                <button
                    class="btn"
                    @click="confirmStore.settle(false)">
                    {{ confirmStore.current.cancelLabel ?? 'Cancel' }}
                </button>
                <button
                    ref="confirmBtn"
                    class="btn"
                    :class="confirmClass"
                    @click="confirmStore.settle(true)">
                    <component
                        :is="ICONS[confirmStore.current.confirmIcon]"
                        v-if="confirmStore.current.confirmIcon"
                        width="13"
                        height="13"
                        aria-hidden="true" />
                    {{ confirmStore.current.confirmLabel ?? 'Confirm' }}
                </button>
            </div>
        </div>
    </div>
</template>
