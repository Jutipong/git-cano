<script setup lang="ts">
    import { cloneFolderError, extractRepoFolderName, isValidCloneFolderName, joinClonePath } from '@shared/clone'
    import { errorMessage } from '@shared/errors'
    import { computed, inject, onMounted, ref, useTemplateRef, watch } from 'vue'
    import ILucideCheck from '~icons/lucide/check'
    import ILucideCircleAlert from '~icons/lucide/circle-alert'
    import ICodiconCloudDownload from '~icons/codicon/cloud-download'
    import ILucideFolderPlus from '~icons/lucide/folder-plus'
    import ILucideRotateCcw from '~icons/lucide/rotate-ccw'

    import { useRepoStore } from '../stores/repo'
    import { useUiTransientStore, type ToastKind } from '../stores/uiTransient'
    import { useModalA11y } from '../utils/modalA11y'
    import CloseXIcon from './CloseXIcon.vue'
    import ThinkSpinner from './ThinkSpinner.vue'

    const emit = defineEmits<{ (e: 'close'): void }>()
    const notify = inject<(m: string, t?: ToastKind) => void>('notify', () => {})
    const repoStore = useRepoStore()
    const uiTransient = useUiTransientStore()

    const url = ref('')
    const parent = ref('')
    const folder = ref('')
    const folderEdited = ref(false)
    const busy = ref(false)
    const pickingParent = ref(false)
    const loadingRoot = ref(true)
    const error = ref('')
    const urlInput = useTemplateRef<HTMLInputElement>('urlInput')
    const dialog = useTemplateRef<HTMLElement>('dialog')

    useModalA11y({
        active: () => true,
        container: dialog,
        initialFocus: urlInput,
        onClose: () => emit('close'),
    })

    const folderProblem = computed(() => (folder.value ? cloneFolderError(folder.value) : 'Folder name is required'))
    // "required" only once the user has started — an untouched dialog shows the neutral hint instead.
    const showFolderProblem = computed(() => !!folderProblem.value && !!(folder.value || url.value.trim()))
    const fullPath = computed(() => {
        if (!parent.value.trim() || !folder.value.trim()) return ''
        return joinClonePath(parent.value, folder.value)
    })

    const canSubmit = computed(
        () =>
            url.value.trim().length > 0 &&
            parent.value.trim().length > 0 &&
            isValidCloneFolderName(folder.value) &&
            !busy.value &&
            !pickingParent.value &&
            !loadingRoot.value
    )

    watch(url, () => {
        error.value = ''
        if (!folderEdited.value) folder.value = extractRepoFolderName(url.value)
    })

    onMounted(() => {
        window.api
            .getLastCloneRoot()
            .then(root => {
                if (root) parent.value = root
            })
            .catch(() => {})
            .finally(() => {
                loadingRoot.value = false
            })
    })

    function onFolderInput() {
        folderEdited.value = true
        error.value = ''
    }

    function resetFolder() {
        folder.value = extractRepoFolderName(url.value)
        folderEdited.value = false
        error.value = ''
    }

    async function pickParent() {
        if (pickingParent.value) return
        pickingParent.value = true
        error.value = ''
        try {
            const dir = await window.api.pickDirectory()
            if (dir) parent.value = dir
        } catch {
        } finally {
            pickingParent.value = false
        }
    }

    async function submit() {
        if (!canSubmit.value) return
        busy.value = true
        error.value = ''
        try {
            const status = await uiTransient.withBusy(
                () => window.api.clone(url.value.trim(), parent.value.trim(), folder.value.trim()),
                'Cloning repository…'
            )
            if (status) {
                repoStore.addTab(status)
                notify('Repository cloned', 'success')
                emit('close')
            }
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
            class="confirm-dialog clone-confirm"
            role="dialog"
            aria-modal="true"
            aria-labelledby="clone-repo-title"
            tabindex="-1">
            <div class="confirm-dialog-header flow prompt-header">
                <div class="prompt-title-row">
                    <i-codicon-cloud-download
                        width="17"
                        height="17"
                        aria-hidden="true" />
                    <strong id="clone-repo-title">Clone repository</strong>
                    <span class="spacer" />
                    <!-- Esc already closes; keeping ✕ out of the Tab order leaves the URL field as the first stop -->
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
            </div>
            <div class="confirm-dialog-body prompt-body">
                <div class="prompt-field">
                    <label
                        for="clone-url"
                        class="prompt-field-label"
                        >Repository URL</label
                    >
                    <input
                        id="clone-url"
                        ref="urlInput"
                        v-model="url"
                        class="prompt-input"
                        autofocus
                        placeholder="https://github.com/user/repo.git"
                        spellcheck="false"
                        :disabled="busy"
                        aria-describedby="clone-url-hint"
                        @input="error = ''"
                        @keydown.enter="submit()" />
                    <span
                        id="clone-url-hint"
                        class="prompt-hint"
                        >HTTPS or SSH address of the remote repository</span
                    >
                </div>
                <div class="prompt-field">
                    <span
                        id="clone-root-label"
                        class="prompt-field-label"
                        >Root folder</span
                    >
                    <button
                        type="button"
                        class="clone-dest-field"
                        :class="{ 'has-value': !!parent }"
                        aria-labelledby="clone-root-label"
                        :disabled="busy || pickingParent || loadingRoot"
                        @click="pickParent()">
                        <i-lucide-folder-plus
                            width="14"
                            height="14"
                            aria-hidden="true" />
                        <span class="clone-dest-text">{{
                            parent || (loadingRoot ? 'Loading last folder…' : pickingParent ? 'Choosing folder…' : 'Choose root folder')
                        }}</span>
                    </button>
                </div>
                <div class="prompt-field">
                    <label
                        for="clone-folder"
                        class="prompt-field-label"
                        >Folder name</label
                    >
                    <div class="clone-folder-row">
                        <input
                            id="clone-folder"
                            v-model="folder"
                            class="prompt-input"
                            :class="{ invalid: showFolderProblem }"
                            placeholder="repo-folder"
                            spellcheck="false"
                            autocomplete="off"
                            :disabled="busy"
                            :aria-invalid="showFolderProblem"
                            aria-describedby="clone-folder-hint"
                            @input="onFolderInput()"
                            @keydown.enter="submit()" />
                        <button
                            v-if="folderEdited"
                            type="button"
                            class="btn clone-reset-btn"
                            title="Reset to name from URL"
                            aria-label="Reset to name from URL"
                            :disabled="busy"
                            @click="resetFolder()">
                            <i-lucide-rotate-ccw
                                width="13"
                                height="13"
                                aria-hidden="true" />
                        </button>
                    </div>
                    <span
                        v-if="showFolderProblem"
                        id="clone-folder-hint"
                        class="prompt-hint error"
                        role="alert">
                        <i-lucide-circle-alert
                            width="12"
                            height="12"
                            aria-hidden="true" />
                        {{ folderProblem }}
                    </span>
                    <span
                        v-else-if="fullPath"
                        id="clone-folder-hint"
                        class="prompt-hint ok"
                        :title="fullPath">
                        <i-lucide-check
                            width="12"
                            height="12"
                            aria-hidden="true" />
                        <span class="prompt-hint-text">Will clone into {{ fullPath }}</span>
                    </span>
                    <span
                        v-else
                        id="clone-folder-hint"
                        class="prompt-hint"
                        >Filled in from the URL</span
                    >
                </div>
                <span
                    v-if="error"
                    class="prompt-hint error"
                    role="alert">
                    <i-lucide-circle-alert
                        width="12"
                        height="12"
                        aria-hidden="true" />
                    {{ error }}
                </span>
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
                    :disabled="!canSubmit"
                    @click="submit()">
                    <ThinkSpinner
                        v-if="busy"
                        compact />
                    <i-codicon-cloud-download
                        v-else
                        width="13"
                        height="13"
                        aria-hidden="true" />
                    {{ busy ? 'Cloning…' : 'Clone' }}
                </button>
            </div>
        </div>
    </div>
</template>
