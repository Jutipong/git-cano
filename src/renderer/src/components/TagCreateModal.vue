<script setup lang="ts">
    import { errorMessage } from '@shared/errors'
    import { computed, inject, onMounted, ref, useTemplateRef } from 'vue'
    import ILucideCheck from '~icons/lucide/check'
    import ILucideCircleAlert from '~icons/lucide/circle-alert'
    import ILucideTag from '~icons/lucide/tag'

    import { useRepoStore } from '../stores/repo'
    import { useUiStore } from '../stores/ui'
    import { useUiTransientStore, type ToastKind } from '../stores/uiTransient'
    import { useModalA11y } from '../utils/modalA11y'
    import AppCheckbox from './AppCheckbox.vue'
    import CloseXIcon from './CloseXIcon.vue'
    import ThinkSpinner from './ThinkSpinner.vue'

    const props = defineProps<{
        commit: { hash: string | null; subject?: string | null; shortHash?: string | null; branchName?: string | null }
    }>()
    const emit = defineEmits<{ (e: 'close'): void }>()
    const notify = inject<(m: string, t?: ToastKind) => void>('notify', () => {})
    const repoStore = useRepoStore()

    const name = ref('')
    const existing = ref<string[]>([])
    const busy = ref(false)
    const phase = ref<'create' | 'push'>('create')
    const error = ref('')
    const ui = useUiStore()
    const nameInput = useTemplateRef<HTMLInputElement>('nameInput')
    const dialog = useTemplateRef<HTMLElement>('dialog')

    useModalA11y({
        active: () => true,
        container: dialog,
        initialFocus: nameInput,
        onClose: () => emit('close'),
    })

    onMounted(async () => {
        try {
            const tags = await window.api.tags()
            existing.value = tags.map(tag => tag.name)
        } catch {}
    })

    const branchLabel = computed(() => {
        const branch = props.commit.branchName?.trim() ?? ''
        return branch.length > 48 ? `${branch.slice(0, 48).trimEnd()}…` : branch
    })
    const shortHash = computed(() => props.commit.shortHash?.trim() || props.commit.hash?.slice(0, 7) || '')
    const subject = computed(() => props.commit.subject?.trim() ?? '')

    /** Full hover text — the From row truncates the subject. */
    const fromTitle = computed(() => subject.value || props.commit.hash || '')

    const TAG_NAME_FORBIDDEN = /[\s~^:?*[\]\\]/
    const TAG_NAME_RULE = 'Spaces and ~ ^ : ? * [ ] \\ are not allowed'

    const isDuplicate = computed(() => {
        const trimmed = name.value.trim()
        return trimmed.length > 0 && existing.value.includes(trimmed)
    })

    /** Live validation for the typed name — empty while the name is blank or valid. */
    const nameIssue = computed(() => {
        const trimmed = name.value.trim()
        if (!trimmed) return ''
        if (TAG_NAME_FORBIDDEN.test(trimmed)) return TAG_NAME_RULE
        if (isDuplicate.value) return `A tag named ${trimmed} already exists`
        return ''
    })
    const shownError = computed(() => error.value || nameIssue.value)
    const isValid = computed(() => !!name.value.trim() && !nameIssue.value)

    async function submit() {
        const trimmed = name.value.trim()
        if (!trimmed || busy.value) return
        if (isDuplicate.value) {
            error.value = `Tag "${trimmed}" already exists`
            return
        }
        if (TAG_NAME_FORBIDDEN.test(trimmed)) {
            error.value = 'Tag name contains invalid characters'
            return
        }
        busy.value = true
        phase.value = 'create'
        error.value = ''
        const transient = useUiTransientStore()
        const push = ui.tagPushToOrigin
        try {
            let pushError: string | null = null
            await transient.withBusy(
                async () => {
                    await window.api.createTag(trimmed, props.commit.hash ?? null)
                    if (push) {
                        transient.busy = 'Pushing tag…'
                        phase.value = 'push'
                        try {
                            await window.api.pushTag(trimmed)
                        } catch (pushErr) {
                            pushError = errorMessage(pushErr)
                        }
                    }
                    await repoStore.refreshWithTags()
                },
                push ? 'Creating and pushing tag…' : 'Creating tag…'
            )
            if (!push) {
                notify(`Tag ${trimmed} created`, 'success')
            } else if (pushError) {
                notify(`Tag ${trimmed} created, but push failed: ${pushError}`, 'error')
            } else {
                notify(`Tag ${trimmed} created and pushed`, 'success')
            }
            emit('close')
        } catch (err) {
            error.value = errorMessage(err)
        } finally {
            busy.value = false
        }
    }
</script>

<template>
    <div class="confirm-dialog-overlay tag-confirm-overlay">
        <div
            ref="dialog"
            class="confirm-dialog tag-confirm"
            role="dialog"
            aria-modal="true"
            aria-labelledby="tag-create-title"
            tabindex="-1">
            <div class="confirm-dialog-header flow prompt-header">
                <div class="prompt-title-row">
                    <i-lucide-tag
                        width="17"
                        height="17"
                        aria-hidden="true" />
                    <strong id="tag-create-title">Create tag</strong>
                    <span class="spacer" />
                    <!-- Esc already closes; keeping ✕ out of the Tab order leaves the input as the first stop -->
                    <button
                        class="icon-btn danger commit-close-btn"
                        tabindex="-1"
                        title="Close (Esc)"
                        aria-label="Close"
                        :disabled="busy"
                        @click="emit('close')">
                        <CloseXIcon />
                    </button>
                </div>
                <div
                    class="prompt-from"
                    :title="fromTitle">
                    <span class="prompt-from-label">From</span>
                    <span
                        class="prompt-from-dot"
                        aria-hidden="true" />
                    <code
                        v-if="branchLabel"
                        class="rebase-base"
                        >{{ branchLabel }}</code
                    >
                    <code
                        v-if="shortHash"
                        class="rebase-base"
                        >{{ shortHash }}</code
                    >
                    <span
                        v-if="subject"
                        class="prompt-from-detail"
                        >{{ subject }}</span
                    >
                </div>
            </div>
            <div class="confirm-dialog-body prompt-body">
                <div class="prompt-field">
                    <input
                        ref="nameInput"
                        v-model="name"
                        class="prompt-input"
                        :class="{ invalid: !!shownError }"
                        autofocus
                        placeholder="Tag name"
                        spellcheck="false"
                        :disabled="busy"
                        :aria-invalid="!!shownError"
                        aria-describedby="tag-create-hint"
                        @input="error = ''"
                        @keydown.enter="submit()" />
                    <span
                        v-if="shownError"
                        id="tag-create-hint"
                        class="prompt-hint error"
                        role="alert">
                        <i-lucide-circle-alert
                            width="12"
                            height="12"
                            aria-hidden="true" />
                        {{ shownError }}
                    </span>
                    <span
                        v-else-if="busy && phase === 'push'"
                        id="tag-create-hint"
                        class="prompt-hint ok">
                        <i-lucide-check
                            width="12"
                            height="12"
                            aria-hidden="true" />
                        Created, pushing to origin…
                    </span>
                    <span
                        v-else-if="isValid"
                        id="tag-create-hint"
                        class="prompt-hint ok">
                        <i-lucide-check
                            width="12"
                            height="12"
                            aria-hidden="true" />
                        Name is available
                    </span>
                    <span
                        v-else
                        id="tag-create-hint"
                        class="prompt-hint"
                        >{{ TAG_NAME_RULE }}</span
                    >
                </div>
                <AppCheckbox
                    v-model="ui.tagPushToOrigin"
                    class="prompt-option"
                    :disabled="busy">
                    Push to origin
                </AppCheckbox>
            </div>
            <div class="confirm-dialog-actions">
                <button
                    class="btn"
                    :disabled="busy"
                    @click="emit('close')">
                    Cancel
                </button>
                <button
                    class="btn primary"
                    :disabled="!isValid || busy"
                    @click="submit()">
                    <ThinkSpinner
                        v-if="busy"
                        compact />
                    <i-lucide-check
                        v-else
                        width="13"
                        height="13" />
                    {{ busy ? (phase === 'push' ? 'Pushing…' : 'Creating…') : 'Create' }}
                </button>
            </div>
        </div>
    </div>
</template>
