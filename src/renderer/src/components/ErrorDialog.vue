<script setup lang="ts">
    import { computed, ref, useTemplateRef, watch } from 'vue'
    import ILucideCheck from '~icons/lucide/check'
    import ILucideChevronRight from '~icons/lucide/chevron-right'
    import ILucideCircleAlert from '~icons/lucide/circle-alert'
    import ILucideCopy from '~icons/lucide/copy'
    import ILucideFile from '~icons/lucide/file'

    import { parseErrorMessage } from '../utils/errorParts'
    import { useModalA11y } from '../utils/modalA11y'
    import CloseXIcon from './CloseXIcon.vue'

    const props = defineProps<{ message: string | null }>()
    const emit = defineEmits<{ (e: 'close'): void }>()
    const closeBtn = useTemplateRef<HTMLButtonElement>('closeBtn')
    const dialog = useTemplateRef<HTMLElement>('dialog')

    const parts = computed(() => (props.message ? parseErrorMessage(props.message) : null))
    const hasBody = computed(() => !!parts.value && (parts.value.files.length > 0 || parts.value.notes.length > 0))
    // Raw output only earns its toggle when the layout above dropped or reshaped something.
    const canShowRaw = computed(() => !!parts.value && parts.value.raw !== parts.value.title)
    const rawOpen = ref(false)
    const COPY_LABELS = { idle: 'Copy error', copied: 'Copied', failed: 'Copy failed' } as const
    const copyState = ref<keyof typeof COPY_LABELS>('idle')
    let copyTimer: ReturnType<typeof setTimeout> | undefined

    watch(
        () => props.message,
        () => {
            rawOpen.value = false
            copyState.value = 'idle'
            clearTimeout(copyTimer)
        }
    )

    function splitPath(path: string): { dir: string; name: string } {
        const slash = path.lastIndexOf('/')
        return { dir: path.slice(0, slash + 1), name: path.slice(slash + 1) }
    }

    // The result stays on the button: notify() would route a failure back into this same dialog and replace the message.
    function copyError() {
        if (!parts.value) return
        navigator.clipboard
            .writeText(parts.value.raw)
            .then(() => (copyState.value = 'copied'))
            .catch(() => (copyState.value = 'failed'))
            .finally(() => {
                clearTimeout(copyTimer)
                copyTimer = setTimeout(() => (copyState.value = 'idle'), 1500)
            })
    }

    useModalA11y({
        active: () => !!props.message,
        container: dialog,
        initialFocus: closeBtn,
        onClose: () => emit('close'),
    })
</script>

<template>
    <div
        v-if="parts"
        class="error-dialog-overlay">
        <div
            ref="dialog"
            class="error-dialog"
            role="alertdialog"
            aria-modal="true"
            aria-live="assertive"
            aria-labelledby="error-dialog-title"
            :aria-describedby="hasBody || canShowRaw ? 'error-dialog-message' : undefined"
            tabindex="-1">
            <div class="error-dialog-header">
                <span
                    class="error-dialog-icon"
                    aria-hidden="true">
                    <i-lucide-circle-alert
                        width="16"
                        height="16" />
                </span>
                <strong id="error-dialog-title">{{ parts.title }}</strong>
                <button
                    class="icon-btn danger commit-close-btn"
                    title="Close"
                    aria-label="Close"
                    @click="emit('close')">
                    <CloseXIcon />
                </button>
            </div>
            <div
                v-if="hasBody || canShowRaw"
                id="error-dialog-message"
                class="error-dialog-body">
                <div
                    v-if="parts.files.length"
                    class="error-dialog-files">
                    <div class="error-dialog-files-head">
                        <span>Files</span>
                        <span>{{ parts.files.length }}</span>
                    </div>
                    <div
                        v-for="file in parts.files"
                        :key="file"
                        class="error-dialog-file"
                        :title="file">
                        <i-lucide-file
                            width="14"
                            height="14"
                            aria-hidden="true" />
                        <span class="error-dialog-file-path">
                            <span class="error-dialog-file-dir">{{ splitPath(file).dir }}</span>{{ splitPath(file).name }}
                        </span>
                    </div>
                </div>
                <p
                    v-for="(note, index) in parts.notes"
                    :key="index"
                    class="error-dialog-note">
                    {{ note }}
                </p>
                <button
                    v-if="canShowRaw"
                    class="error-dialog-raw-toggle"
                    :class="{ open: rawOpen }"
                    :aria-expanded="rawOpen"
                    @click="rawOpen = !rawOpen">
                    <i-lucide-chevron-right
                        width="12"
                        height="12"
                        aria-hidden="true" />
                    Raw output
                </button>
                <pre
                    v-if="rawOpen"
                    class="error-dialog-raw">{{ parts.raw }}</pre>
            </div>
            <div class="error-dialog-actions">
                <button
                    class="btn"
                    @click="copyError">
                    <i-lucide-check
                        v-if="copyState === 'copied'"
                        width="13"
                        height="13"
                        aria-hidden="true" />
                    <i-lucide-copy
                        v-else
                        width="13"
                        height="13"
                        aria-hidden="true" />
                    {{ COPY_LABELS[copyState] }}
                </button>
                <span class="spacer" />
                <button
                    ref="closeBtn"
                    class="btn primary"
                    @click="emit('close')">
                    <i-lucide-check
                        width="13"
                        height="13"
                        aria-hidden="true" />
                    Close
                </button>
            </div>
        </div>
    </div>
</template>
