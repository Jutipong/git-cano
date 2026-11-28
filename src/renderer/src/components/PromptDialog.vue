<script setup lang="ts">
    import { computed, onBeforeUnmount, onMounted, ref, useTemplateRef, watch } from 'vue'
    import ILucideCheck from '~icons/lucide/check'
    import ILucideCircleAlert from '~icons/lucide/circle-alert'
    import ILucideGitBranch from '~icons/lucide/git-branch'

    import { usePromptStore, type PromptResult } from '../stores/prompt'
    import { useUiStore } from '../stores/ui'
    import { useModalA11y } from '../utils/modalA11y'
    import AppCheckbox from './AppCheckbox.vue'
    import CloseXIcon from './CloseXIcon.vue'

    import type { LocalChangesMode } from '@shared/types'

    const promptStore = usePromptStore()
    const ui = useUiStore()
    const input = ref<HTMLInputElement | null>(null)
    const dialog = useTemplateRef<HTMLElement>('dialog')
    const value = ref('')
    const error = ref('')
    const checkout = ref(true)
    const localChanges = ref<LocalChangesMode>(ui.localChangesMode ?? 'stash')

    const LOCAL_CHANGE_OPTIONS: { value: LocalChangesMode; label: string }[] = [
        { value: 'keep', label: 'Keep' },
        { value: 'stash', label: 'Stash & reapply' },
        { value: 'discard', label: 'Discard' },
    ]

    const REF_NAME_FORBIDDEN = /[\s~^:?*[\]\\]/
    const REF_NAME_RULE = 'Spaces and ~ ^ : ? * [ ] \\ are not allowed'

    const existing = computed(() => promptStore.current?.existing ?? [])
    const isBranch = computed(() => !!promptStore.current?.branchOptions)
    const isDuplicate = computed(() => {
        const trimmed = value.value.trim()
        return trimmed.length > 0 && existing.value.includes(trimmed)
    })

    /** Live validation for the typed name — empty while the name is blank or valid. */
    const nameIssue = computed(() => {
        const trimmed = value.value.trim()
        if (!trimmed) return ''
        if (REF_NAME_FORBIDDEN.test(trimmed)) return REF_NAME_RULE
        if (isDuplicate.value) return isBranch.value ? `A branch named ${trimmed} already exists` : `${trimmed} already exists`
        return ''
    })
    const shownError = computed(() => error.value || nameIssue.value)
    const isValid = computed(() => !!value.value.trim() && !nameIssue.value)

    const blocked = computed(() => !isValid.value)

    function submit() {
        const trimmed = value.value.trim()
        if (!trimmed) {
            error.value = 'Enter a name'
            return
        }
        if (REF_NAME_FORBIDDEN.test(trimmed)) {
            error.value = 'Name contains invalid characters'
            return
        }
        if (isDuplicate.value) {
            error.value = `${trimmed} already exists`
            return
        }
        const result: PromptResult = {
            name: trimmed,
            checkout: isBranch.value ? checkout.value : false,
            localChanges: isBranch.value ? localChanges.value : 'keep',
        }
        promptStore.settle(result)
    }

    function onKey(event: KeyboardEvent) {
        if (!promptStore.current || event.key !== 'Enter') return
        // Let the focused button handle its own Enter (Cancel must cancel, not submit).
        if (event.target instanceof Element && event.target.closest('button')) return
        event.preventDefault()
        submit()
    }

    useModalA11y({
        active: () => !!promptStore.current,
        container: dialog,
        initialFocus: input,
        onClose: () => promptStore.settle(null),
    })

    watch(
        () => promptStore.current,
        current => {
            value.value = current?.defaultValue ?? ''
            error.value = ''
            checkout.value = current?.branchOptions?.checkout ?? true
            localChanges.value = ui.localChangesMode ?? 'stash'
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
        v-if="promptStore.current"
        class="confirm-dialog-overlay">
        <div
            ref="dialog"
            class="confirm-dialog"
            role="dialog"
            aria-modal="true"
            aria-labelledby="prompt-dialog-title"
            :aria-describedby="promptStore.current.message ? 'prompt-dialog-message' : undefined"
            tabindex="-1">
            <div class="confirm-dialog-header flow prompt-header">
                <div class="prompt-title-row">
                    <i-lucide-git-branch
                        width="17"
                        height="17"
                        aria-hidden="true" />
                    <strong id="prompt-dialog-title">{{ promptStore.current.title }}</strong>
                    <span class="spacer" />
                    <!-- Esc already closes; keeping ✕ out of the Tab order leaves the input as the first stop -->
                    <button
                        class="icon-btn danger commit-close-btn"
                        tabindex="-1"
                        title="Close (Esc)"
                        aria-label="Close"
                        @click="promptStore.settle(null)">
                        <CloseXIcon />
                    </button>
                </div>
                <div
                    v-if="promptStore.current.chip"
                    class="prompt-from"
                    :title="promptStore.current.chipDetail || promptStore.current.chip">
                    <span class="prompt-from-label">From</span>
                    <span
                        class="prompt-from-dot"
                        aria-hidden="true" />
                    <code class="rebase-base">{{ promptStore.current.chip }}</code>
                    <span
                        v-if="promptStore.current.chipDetail"
                        class="prompt-from-detail"
                        >{{ promptStore.current.chipDetail }}</span
                    >
                </div>
            </div>
            <div class="confirm-dialog-body prompt-body">
                <pre
                    v-if="promptStore.current.message"
                    id="prompt-dialog-message"
                    >{{ promptStore.current.message }}</pre>
                <div class="prompt-field">
                    <input
                        ref="input"
                        v-model="value"
                        class="prompt-input"
                        :class="{ invalid: !!shownError }"
                        :placeholder="promptStore.current.placeholder ?? ''"
                        spellcheck="false"
                        :aria-invalid="!!shownError"
                        aria-describedby="prompt-hint"
                        @input="error = ''" />
                    <span
                        v-if="shownError"
                        id="prompt-hint"
                        class="prompt-hint error"
                        role="alert">
                        <i-lucide-circle-alert
                            width="12"
                            height="12"
                            aria-hidden="true" />
                        {{ shownError }}
                    </span>
                    <span
                        v-else-if="isValid"
                        id="prompt-hint"
                        class="prompt-hint ok">
                        <i-lucide-check
                            width="12"
                            height="12"
                            aria-hidden="true" />
                        Name is available
                    </span>
                    <span
                        v-else
                        id="prompt-hint"
                        class="prompt-hint"
                        >{{ REF_NAME_RULE }}</span
                    >
                </div>
                <template v-if="isBranch">
                    <AppCheckbox
                        v-model="checkout"
                        class="prompt-option">
                        Check out after create
                    </AppCheckbox>
                    <div
                        class="prompt-choice"
                        :class="{ disabled: !checkout }">
                        <span
                            id="prompt-local-label"
                            class="prompt-choice-label"
                            >Local changes</span
                        >
                        <div
                            class="segmented prompt-segmented"
                            role="radiogroup"
                            aria-labelledby="prompt-local-label">
                            <button
                                v-for="opt in LOCAL_CHANGE_OPTIONS"
                                :key="opt.value"
                                type="button"
                                role="radio"
                                class="segmented-btn labeled"
                                :class="{ active: localChanges === opt.value, danger: opt.value === 'discard' }"
                                :aria-checked="localChanges === opt.value"
                                :disabled="!checkout"
                                @click="localChanges = opt.value">
                                {{ opt.label }}
                            </button>
                        </div>
                    </div>
                </template>
            </div>
            <div class="confirm-dialog-actions">
                <button
                    class="btn"
                    @click="promptStore.settle(null)">
                    Cancel
                </button>
                <button
                    class="btn primary"
                    :disabled="blocked"
                    @click="submit()">
                    <i-lucide-check
                        width="13"
                        height="13"
                        aria-hidden="true" />
                    {{ promptStore.current.confirmLabel ?? 'OK' }}
                </button>
            </div>
        </div>
    </div>
</template>
