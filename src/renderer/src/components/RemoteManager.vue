<script setup lang="ts">
    import { errorMessage } from '@shared/errors'
    import { inject, onMounted, ref } from 'vue'
    import ILucideCheck from '~icons/lucide/check'
    import ILucidePlugZap from '~icons/lucide/plug-zap'
    import ILucidePlus from '~icons/lucide/plus'

    import { useUiTransientStore, type ToastKind } from '../stores/uiTransient'
    import ThinkSpinner from './ThinkSpinner.vue'

    const props = defineProps<{ refresh: () => Promise<unknown> }>()
    const notify = inject<(m: string, t?: ToastKind) => void>('notify', () => {})

    const originUrl = ref('')
    const hasOrigin = ref(false)
    const loaded = ref(false)
    const saving = ref(false)

    async function load() {
        try {
            const remotes = await window.api.remotesFull()
            const origin = remotes.find(r => r.name === 'origin')
            hasOrigin.value = !!origin
            originUrl.value = origin?.url ?? ''
        } catch (error) {
            notify(String(error))
        } finally {
            loaded.value = true
        }
    }
    onMounted(load)

    async function run(fn: () => Promise<unknown>, successMessage: string) {
        try {
            await useUiTransientStore().withBusy(fn, 'Working…')
            await load()
            await props.refresh()
            notify(successMessage, 'success')
        } catch (error) {
            notify(errorMessage(error))
        }
    }

    async function save() {
        const url = originUrl.value.trim()
        if (!url || saving.value) return
        saving.value = true
        try {
            await window.api.setRemoteUrl('origin', url)
            notify('Remote URL saved', 'success')
        } catch (error) {
            notify(errorMessage(error))
        } finally {
            saving.value = false
        }
    }

    function addOrigin() {
        const url = originUrl.value.trim()
        if (!url) return
        void run(() => window.api.addRemote('origin', url), 'Remote origin added')
    }

    const testing = ref(false)
    async function testUrl() {
        const url = originUrl.value.trim()
        if (!url || testing.value) return
        testing.value = true
        try {
            const result = await window.api.testRemoteUrl(url)
            notify(result.message, result.ok ? 'success' : 'error')
        } catch (error) {
            notify(errorMessage(error))
        } finally {
            testing.value = false
        }
    }
</script>

<template>
    <section class="settings-group">
        <h3 class="settings-group-label">Origin <span class="settings-group-note">· this repository</span></h3>
        <div class="settings-card">
            <div class="settings-row stack">
                <div class="remote-list">
                    <div
                        v-if="loaded && hasOrigin"
                        class="remote-row">
                        <span class="remote-name">origin</span>
                        <input
                            v-model="originUrl"
                            class="remote-url"
                            placeholder="https://github.com/user/repo.git"
                            @keydown.enter.prevent="save()" />
                    </div>
                    <span
                        v-else-if="loaded"
                        class="settings-row-hint"
                        >origin is not configured yet</span
                    >
                </div>

                <form
                    v-if="loaded && !hasOrigin"
                    class="remote-add origin-add"
                    @submit.prevent="addOrigin()">
                    <input
                        v-model="originUrl"
                        placeholder="https://github.com/user/repo.git" />
                    <button
                        type="submit"
                        class="btn primary">
                        <i-lucide-plus
                            width="13"
                            height="13" />
                        Add origin
                    </button>
                </form>

                <div class="settings-row-actions">
                    <button
                        class="btn success"
                        :disabled="!originUrl.trim() || testing"
                        title="Check that this URL is reachable"
                        @click="testUrl()">
                        <ThinkSpinner
                            v-if="testing"
                            compact />
                        <i-lucide-plug-zap
                            v-else
                            width="13"
                            height="13" />
                        {{ testing ? 'Testing…' : 'Test URL' }}
                    </button>
                    <span class="spacer" />
                    <button
                        class="btn primary"
                        :disabled="saving || !hasOrigin || !originUrl.trim()"
                        @click="save()">
                        <i-lucide-check
                            width="13"
                            height="13" />
                        Save
                    </button>
                </div>
            </div>
        </div>
    </section>
</template>
