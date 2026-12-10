<script setup lang="ts">
    import { errorMessage } from '@shared/errors'
    import { computed, inject, onMounted, ref } from 'vue'
    import ILucideCheck from '~icons/lucide/check'
    import ILucideDownload from '~icons/lucide/download'
    import ILucideExternalLink from '~icons/lucide/external-link'
    import ILucideRefreshCw from '~icons/lucide/refresh-cw'
    import ILucideRotateCcw from '~icons/lucide/rotate-ccw'

    import { REFRESH_INTERVAL_OPTIONS, TOAST_DURATION_OPTIONS, UPDATE_CHECK_HOURS_OPTIONS, useUiStore } from '../../stores/ui'
    import { useUpdaterStore } from '../../stores/updater'
    import { confirmDialog } from '../../utils/confirm'
    import { isWindows } from '../../utils/shortcuts'
    import AppSwitch from '../AppSwitch.vue'
    import ThinkSpinner from '../ThinkSpinner.vue'

    import type { ToastKind } from '../../stores/uiTransient'

    const notify = inject<(m: string, t?: ToastKind) => void>('notify', () => {})
    const ui = useUiStore()
    const updater = useUpdaterStore()

    // Performance toggles persisted main-side in settings.json
    const statusAccelerators = ref(false)
    const worktreeWatcher = ref(true)
    // Rendering (Windows only): both shells read it once at launch.
    const showHardwareAcceleration = isWindows
    const hardwareAcceleration = ref(false)
    onMounted(async () => {
        statusAccelerators.value = await window.api.getStatusAccelerators().catch(() => false)
        worktreeWatcher.value = await window.api.getWorktreeWatcher().catch(() => true)
        if (showHardwareAcceleration)
            hardwareAcceleration.value = await window.api.getHardwareAcceleration().catch(() => false)
    })
    async function toggleStatusAccelerators() {
        const next = !statusAccelerators.value
        statusAccelerators.value = next
        try {
            await window.api.setStatusAccelerators(next)
        } catch (error) {
            statusAccelerators.value = !next
            notify(errorMessage(error), 'error')
        }
    }
    async function toggleWorktreeWatcher() {
        const next = !worktreeWatcher.value
        worktreeWatcher.value = next
        try {
            await window.api.setWorktreeWatcher(next)
        } catch (error) {
            worktreeWatcher.value = !next
            notify(errorMessage(error), 'error')
        }
    }

    async function setHardwareAcceleration(enabled: boolean) {
        if (enabled === hardwareAcceleration.value) return
        hardwareAcceleration.value = enabled
        try {
            await window.api.setHardwareAcceleration(enabled)
            notify('Restart Git Cano to apply the rendering setting', 'info')
        } catch (error) {
            hardwareAcceleration.value = !enabled
            notify(errorMessage(error), 'error')
        }
    }

    const updateChecking = computed(() => updater.status === 'checking')
    const updateStatus = computed<string | null>(() => {
        if (updater.status === 'checking') return 'Checking…'
        if (updater.status === 'downloading') return `Downloading… ${updater.progress}%`
        if (updater.status === 'downloaded')
            return `Ready to install ${updater.downloadedVersion || updater.latestVersion} — restart to apply`
        if (updater.status === 'available' && updater.currentVersion) {
            const base = `Update available: v${updater.currentVersion} → ${updater.latestVersion}`
            return updater.error ? `${base} · last download failed: ${updater.error}` : base
        }
        if (updater.status === 'up-to-date' && updater.currentVersion)
            return updater.latestVersion
                ? `You're up to date (v${updater.currentVersion})`
                : `Current v${updater.currentVersion} · no releases published yet`
        if (updater.status === 'error' && updater.error) return `Check failed: ${updater.error}`
        return null
    })
    function checkForUpdateManual() {
        void updater.checkForUpdate(true, notify)
    }
    function downloadUpdateManual() {
        void updater.downloadUpdate(notify)
    }
    function installUpdateManual() {
        void updater.installUpdate(notify)
    }
    function openReleaseManual() {
        void updater.openRelease(notify)
    }
    const REFRESH_OPTIONS = REFRESH_INTERVAL_OPTIONS.map(value => ({ value, label: `${value}m` }))
    const UPDATE_OPTIONS = UPDATE_CHECK_HOURS_OPTIONS.map(value => ({ value, label: value === 0 ? 'Off' : `${value}h` }))
    const TOAST_OPTIONS = TOAST_DURATION_OPTIONS.map(value => ({ value, label: `${value}s` }))
    async function resetGeneral() {
        const ok = await confirmDialog({
            title: 'Reset general settings',
            message: 'General options go back to their defaults.',
            confirmLabel: 'Reset',
            tone: 'danger',
            icon: 'reset',
            confirmIcon: 'reset',
        })
        if (!ok) return
        ui.resetGeneral()
        await window.api.setWorktreeWatcher(true).catch(() => {})
        worktreeWatcher.value = true
        if (showHardwareAcceleration && hardwareAcceleration.value) {
            await window.api.setHardwareAcceleration(false).catch(() => {})
            hardwareAcceleration.value = false
        }
        notify('Settings reset to defaults', 'success')
    }
</script>

<template>
    <section class="settings-group">
        <h3 class="settings-group-label">Updates</h3>
        <div class="settings-card">
            <div class="settings-row">
                <div class="settings-row-text">
                    <span class="settings-row-label">{{ updateStatus ?? 'Check GitHub Releases for a newer version' }}</span>
                    <span class="settings-row-hint"
                        >The installed Windows app downloads and installs here; macOS downloads manually.</span
                    >
                </div>
                <div class="settings-row-actions">
                    <button
                        class="btn"
                        :disabled="updateChecking"
                        title="Check GitHub Releases for a newer version now"
                        @click="checkForUpdateManual()">
                        <i-lucide-refresh-cw
                            v-if="!updateChecking"
                            width="13"
                            height="13" />
                        <ThinkSpinner
                            v-else
                            compact />
                        {{ updateChecking ? 'Checking…' : 'Check now' }}
                    </button>
                    <button
                        v-if="updater.status === 'available' && updater.canAuto !== false"
                        class="btn primary"
                        title="Download the update in the background"
                        @click="downloadUpdateManual()">
                        <i-lucide-download
                            width="13"
                            height="13" />
                        Download
                    </button>
                    <button
                        v-if="updater.status === 'available' && updater.canAuto === false"
                        class="btn primary"
                        title="Open the release page to download manually"
                        @click="openReleaseManual()">
                        <i-lucide-external-link
                            width="13"
                            height="13" />
                        Download
                    </button>
                    <button
                        v-if="updater.status === 'downloaded'"
                        class="btn primary"
                        title="Restart the app to install the downloaded update"
                        @click="installUpdateManual()">
                        <i-lucide-refresh-cw
                            width="13"
                            height="13" />
                        Restart to install
                    </button>
                </div>
            </div>
            <div
                v-if="updater.status === 'downloading'"
                class="update-progress"
                role="progressbar"
                :aria-valuenow="updater.progress"
                aria-valuemin="0"
                aria-valuemax="100">
                <div
                    class="update-progress-bar"
                    :style="{ width: `${updater.progress}%` }" />
            </div>
            <div class="settings-row">
                <div class="settings-row-text">
                    <span
                        id="update-check-label"
                        class="settings-row-label"
                        >Check for updates every</span
                    >
                    <span class="settings-row-hint">Off = manual check only.</span>
                </div>
                <div
                    class="segmented settings-segmented"
                    role="group"
                    aria-labelledby="update-check-label">
                    <button
                        v-for="option in UPDATE_OPTIONS"
                        :key="option.value"
                        type="button"
                        class="segmented-btn labeled"
                        :class="{ active: ui.updateCheckHours === option.value }"
                        :aria-pressed="ui.updateCheckHours === option.value"
                        @click="ui.updateCheckHours = option.value">
                        {{ option.label }}
                    </button>
                </div>
            </div>
        </div>
    </section>

    <section class="settings-group">
        <h3 class="settings-group-label">Refresh</h3>
        <div class="settings-card">
            <div class="settings-row">
                <div class="settings-row-text">
                    <span
                        id="refresh-interval-label"
                        class="settings-row-label"
                        >Auto-refresh interval</span
                    >
                </div>
                <div
                    class="segmented settings-segmented"
                    role="group"
                    aria-labelledby="refresh-interval-label">
                    <button
                        v-for="option in REFRESH_OPTIONS"
                        :key="option.value"
                        type="button"
                        class="segmented-btn labeled"
                        :class="{ active: ui.refreshInterval === option.value }"
                        :aria-pressed="ui.refreshInterval === option.value"
                        :title="`${option.value} min`"
                        @click="ui.refreshInterval = option.value">
                        {{ option.label }}
                    </button>
                </div>
            </div>
        </div>
    </section>

    <section class="settings-group">
        <h3 class="settings-group-label">Notifications</h3>
        <div class="settings-card">
            <div class="settings-row">
                <div class="settings-row-text">
                    <span
                        id="toast-duration-label"
                        class="settings-row-label"
                        >Toast auto-dismiss after</span
                    >
                    <span class="settings-row-hint">Hovering a toast pauses its countdown.</span>
                </div>
                <div
                    class="segmented settings-segmented"
                    role="group"
                    aria-labelledby="toast-duration-label">
                    <button
                        v-for="option in TOAST_OPTIONS"
                        :key="option.value"
                        type="button"
                        class="segmented-btn labeled"
                        :class="{ active: ui.toastDurationSec === option.value }"
                        :aria-pressed="ui.toastDurationSec === option.value"
                        @click="ui.toastDurationSec = option.value">
                        {{ option.label }}
                    </button>
                </div>
            </div>
        </div>
    </section>

    <section class="settings-group">
        <h3 class="settings-group-label">Performance</h3>
        <div class="settings-card">
            <div class="settings-row">
                <div class="settings-row-text">
                    <span
                        id="worktree-watcher-label"
                        class="settings-row-label"
                        >Watch working tree for changes</span
                    >
                    <span class="settings-row-hint">
                        Updates the Changes panel as files change on disk, including edits from other apps and agents. Takes effect
                        immediately; turn off on very large repositories.
                    </span>
                </div>
                <AppSwitch
                    :model-value="worktreeWatcher"
                    labelled-by="worktree-watcher-label"
                    @update:model-value="toggleWorktreeWatcher" />
            </div>
            <div
                v-if="isWindows"
                class="settings-row">
                <div class="settings-row-text">
                    <span
                        id="status-accelerators-label"
                        class="settings-row-label"
                        >Speed up git status (large repos)</span
                    >
                    <span class="settings-row-hint">
                        Lets git cache worktree state (fsmonitor + untracked cache) so refreshes are much faster. Writes to each opened
                        repository's local git config; takes effect the next time the repo is opened.
                    </span>
                </div>
                <AppSwitch
                    :model-value="statusAccelerators"
                    labelled-by="status-accelerators-label"
                    @update:model-value="toggleStatusAccelerators" />
            </div>
            <div
                v-if="showHardwareAcceleration"
                class="settings-row">
                <div class="settings-row-text">
                    <span
                        id="hardware-acceleration-label"
                        class="settings-row-label"
                        >Rendering</span
                    >
                    <span class="settings-row-hint">
                        <template v-if="hardwareAcceleration"
                            >Uses about 40 MB more memory; the screen is drawn on the GPU. Smoother on very large or high-resolution
                            displays. Takes effect after restarting Git Cano.</template
                        >
                        <template v-else
                            >Saves about 40 MB of memory; the screen is drawn on the CPU. Best for most displays. Takes effect after
                            restarting Git Cano.</template
                        >
                    </span>
                </div>
                <div
                    class="segmented settings-segmented"
                    role="group"
                    aria-labelledby="hardware-acceleration-label">
                    <button
                        type="button"
                        class="segmented-btn labeled"
                        :class="{ active: !hardwareAcceleration }"
                        :aria-pressed="!hardwareAcceleration"
                        @click="setHardwareAcceleration(false)">
                        CPU render
                    </button>
                    <button
                        type="button"
                        class="segmented-btn labeled"
                        :class="{ active: hardwareAcceleration }"
                        :aria-pressed="hardwareAcceleration"
                        @click="setHardwareAcceleration(true)">
                        GPU render
                    </button>
                </div>
            </div>
        </div>
    </section>

    <div class="settings-footer">
        <span class="settings-footer-note">
            <i-lucide-check
                width="13"
                height="13" />
            Changes apply instantly
        </span>
        <span class="spacer" />
        <button
            class="btn settings-reset-btn"
            title="Restore general settings to defaults"
            @click="resetGeneral()">
            <i-lucide-rotate-ccw
                width="13"
                height="13" />
            Reset general
        </button>
    </div>
</template>
