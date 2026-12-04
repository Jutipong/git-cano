<script setup lang="ts">
    import { computed, onBeforeUnmount, onMounted, ref, useTemplateRef, watch } from 'vue'
    import ILucideCheck from '~icons/lucide/check'
    import ILucideGitBranch from '~icons/lucide/git-branch'

    import { useRepoStore } from '../stores/repo'
    import { useSwitchStore } from '../stores/switch'
    import { useUiStore } from '../stores/ui'
    import { useModalA11y } from '../utils/modalA11y'
    import CloseXIcon from './CloseXIcon.vue'

    import type { LocalChangesMode } from '@shared/types'

    const switchStore = useSwitchStore()
    const repoStore = useRepoStore()
    const ui = useUiStore()
    const dialog = useTemplateRef<HTMLElement>('dialog')
    const localChanges = ref<LocalChangesMode>(ui.localChangesMode ?? 'stash')

    const currentBranch = computed(() => repoStore.repo?.branch ?? '')
    const changedCount = computed(() => repoStore.repo?.files.length ?? 0)
    const changedLabel = computed(() => `${changedCount.value} changed file${changedCount.value === 1 ? '' : 's'}`)

    // Same three choices and labels as the branch create dialog (PromptDialog.vue), so both read alike.
    const LOCAL_CHANGE_OPTIONS: { value: LocalChangesMode; label: string }[] = [
        { value: 'keep', label: 'Keep' },
        { value: 'stash', label: 'Stash & reapply' },
        { value: 'discard', label: 'Discard' },
    ]

    useModalA11y({
        active: () => !!switchStore.current,
        container: dialog,
        onClose: () => switchStore.settle(null),
    })

    function onKey(event: KeyboardEvent) {
        if (!switchStore.current || event.key !== 'Enter') return
        // Let the focused button handle its own Enter (Cancel must cancel, not confirm).
        if (event.target instanceof Element && event.target.closest('button')) return
        event.preventDefault()
        switchStore.settle(localChanges.value)
    }

    watch(
        () => switchStore.current,
        current => {
            if (current) localChanges.value = ui.localChangesMode ?? 'stash'
        },
        { flush: 'post' }
    )

    watch(localChanges, value => {
        ui.localChangesMode = value
    })

    onMounted(() => document.addEventListener('keydown', onKey))
    onBeforeUnmount(() => document.removeEventListener('keydown', onKey))
</script>

<template>
    <div
        v-if="switchStore.current"
        class="confirm-dialog-overlay">
        <div
            ref="dialog"
            class="confirm-dialog"
            role="dialog"
            aria-modal="true"
            aria-labelledby="switch-dialog-title"
            tabindex="-1">
            <div class="confirm-dialog-header flow prompt-header">
                <div class="prompt-title-row">
                    <i-lucide-git-branch
                        width="17"
                        height="17"
                        aria-hidden="true" />
                    <strong id="switch-dialog-title">Switch branch</strong>
                    <span class="spacer" />
                    <!-- Esc already closes; keeping ✕ out of the Tab order leaves the target field as the first stop -->
                    <button
                        class="icon-btn danger commit-close-btn"
                        tabindex="-1"
                        title="Close (Esc)"
                        aria-label="Close"
                        @click="switchStore.settle(null)">
                        <CloseXIcon />
                    </button>
                </div>
                <div
                    v-if="currentBranch"
                    class="prompt-from">
                    <span class="prompt-from-label">From</span>
                    <span
                        class="prompt-from-dot"
                        aria-hidden="true" />
                    <code class="rebase-base">{{ currentBranch }}</code>
                    <span class="prompt-from-detail">{{ changedLabel }}</span>
                </div>
            </div>
            <div class="confirm-dialog-body prompt-body">
                <div class="prompt-field">
                    <span
                        id="switch-target-label"
                        class="prompt-field-label"
                        >Switch to</span
                    >
                    <input
                        class="prompt-input"
                        :value="switchStore.current.branch"
                        readonly
                        aria-labelledby="switch-target-label" />
                </div>
                <div class="prompt-choice">
                    <span
                        id="switch-local-label"
                        class="prompt-choice-label"
                        >Local changes</span
                    >
                    <div
                        class="segmented prompt-segmented"
                        role="radiogroup"
                        aria-labelledby="switch-local-label">
                        <button
                            v-for="opt in LOCAL_CHANGE_OPTIONS"
                            :key="opt.value"
                            type="button"
                            role="radio"
                            class="segmented-btn labeled"
                            :class="{ active: localChanges === opt.value, danger: opt.value === 'discard' }"
                            :aria-checked="localChanges === opt.value"
                            @click="localChanges = opt.value">
                            {{ opt.label }}
                        </button>
                    </div>
                </div>
            </div>
            <div class="confirm-dialog-actions">
                <button
                    class="btn"
                    @click="switchStore.settle(null)">
                    Cancel
                </button>
                <button
                    class="btn primary"
                    @click="switchStore.settle(localChanges)">
                    <i-lucide-check
                        width="13"
                        height="13"
                        aria-hidden="true" />
                    Switch
                </button>
            </div>
        </div>
    </div>
</template>
