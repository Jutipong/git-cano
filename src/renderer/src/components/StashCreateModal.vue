<script setup lang="ts">
    import { errorMessage } from '@shared/errors'
    import { useTemplateRef, computed, inject, onMounted, ref } from 'vue'
    import ILucideArchive from '~icons/lucide/archive'
    import ILucideCheck from '~icons/lucide/check'
    import ILucideCircleAlert from '~icons/lucide/circle-alert'

    import { useRepoStore } from '../stores/repo'
    import { useUiTransientStore, type ToastKind } from '../stores/uiTransient'
    import { useModalA11y } from '../utils/modalA11y'
    import CloseXIcon from './CloseXIcon.vue'
    import ThinkSpinner from './ThinkSpinner.vue'

    const emit = defineEmits<{ (e: 'close'): void }>()
    const notify = inject<(m: string, t?: ToastKind) => void>('notify', () => {})
    const repoStore = useRepoStore()
    const uiTransient = useUiTransientStore()

    const message = ref('')
    const existing = ref<string[]>([])
    const busy = ref(false)
    const error = ref('')
    const messageInput = useTemplateRef<HTMLInputElement>('messageInput')
    const dialog = useTemplateRef<HTMLElement>('dialog')

    useModalA11y({
        active: () => true,
        container: dialog,
        initialFocus: messageInput,
        onClose: () => emit('close'),
    })

    const normalizeMessage = (value: string) => value.replace(/^On [^:]+: /, '').trim()

    const isDuplicate = computed(() => {
        const text = normalizeMessage(message.value)
        return text.length > 0 && existing.value.some(stash => normalizeMessage(stash) === text)
    })

    const isValid = computed(() => !!message.value.trim() && !isDuplicate.value)
    const shownError = computed(() => error.value || (isDuplicate.value ? 'A stash with this message already exists' : ''))

    /** From row: the branch the changes come from and how many files the stash will take. */
    const branchName = computed(() => repoStore.repo?.branch ?? '')
    const changedCount = computed(() => repoStore.repo?.files.length ?? 0)
    const changedLabel = computed(() => `${changedCount.value} changed file${changedCount.value === 1 ? '' : 's'}`)

    onMounted(async () => {
        try {
            const stashes = await window.api.stashes()
            existing.value = stashes.map(stash => stash.message)
        } catch {}
    })

    async function submit() {
        const text = message.value.trim()
        if (!text || busy.value) return
        if (isDuplicate.value) {
            error.value = 'A stash with this message already exists'
            return
        }
        busy.value = true
        error.value = ''
        try {
            await uiTransient.withBusy(async () => {
                await window.api.createStash(text)
                await repoStore.refresh()
            }, 'Creating stash…')
            uiTransient.bumpStashList()
            notify('Changes stashed', 'success')
            emit('close')
        } catch (err) {
            error.value = errorMessage(err)
        } finally {
            busy.value = false
        }
    }
</script>

<template>
    <div class="confirm-dialog-overlay">
        <div
            ref="dialog"
            class="confirm-dialog"
            role="dialog"
            aria-modal="true"
            aria-labelledby="stash-create-title"
            tabindex="-1">
            <div class="confirm-dialog-header flow prompt-header">
                <div class="prompt-title-row">
                    <i-lucide-archive
                        width="17"
                        height="17"
                        aria-hidden="true" />
                    <strong id="stash-create-title">Create stash</strong>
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
                    v-if="branchName"
                    class="prompt-from">
                    <span class="prompt-from-label">From</span>
                    <span
                        class="prompt-from-dot"
                        aria-hidden="true" />
                    <code class="rebase-base">{{ branchName }}</code>
                    <span class="prompt-from-detail">{{ changedLabel }}</span>
                </div>
            </div>
            <div class="confirm-dialog-body prompt-body">
                <div class="prompt-field">
                    <input
                        ref="messageInput"
                        v-model="message"
                        class="prompt-input"
                        :class="{ invalid: !!shownError }"
                        autofocus
                        placeholder="Stash message"
                        spellcheck="false"
                        :disabled="busy"
                        :aria-invalid="!!shownError"
                        aria-describedby="stash-create-hint"
                        @input="error = ''"
                        @keydown.enter="submit()" />
                    <span
                        v-if="shownError"
                        id="stash-create-hint"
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
                        id="stash-create-hint"
                        class="prompt-hint ok">
                        <i-lucide-check
                            width="12"
                            height="12"
                            aria-hidden="true" />
                        Ready to stash
                    </span>
                    <span
                        v-else
                        id="stash-create-hint"
                        class="prompt-hint"
                        >Describe what these changes are</span
                    >
                </div>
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
                    {{ busy ? 'Saving…' : 'Save' }}
                </button>
            </div>
        </div>
    </div>
</template>
