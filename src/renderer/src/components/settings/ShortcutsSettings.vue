<script setup lang="ts">
    import { inject, onBeforeUnmount, ref, watch } from 'vue'
    import ILucideKeyboard from '~icons/lucide/keyboard'
    import ILucidePencil from '~icons/lucide/pencil'
    import ILucideRotateCcw from '~icons/lucide/rotate-ccw'

    import { useRepoStore } from '../../stores/repo'
    import { useUiStore } from '../../stores/ui'
    import { confirmDialog } from '../../utils/confirm'
    import {
        CUSTOM_SHORTCUT_IDS,
        eventToCombo,
        formatCombo,
        formatComboMac,
        isReservedCombo,
        isValidSyncCombo,
        type CustomShortcutId,
        type ShortcutPlatform,
    } from '../../utils/shortcuts'

    import type { ToastKind } from '../../stores/uiTransient'

    const notify = inject<(m: string, t?: ToastKind) => void>('notify', () => {})
    const ui = useUiStore()
    const repoStore = useRepoStore()

    const SHORTCUT_LABELS: Record<CustomShortcutId, string> = {
        fetch: 'Fetch',
        pull: 'Pull',
        push: 'Push',
        openRepo: 'Open repo',
        cloneRepo: 'Clone repo',
        searchCommits: 'Search commits',
        settings: 'Open settings',
        commandPalette: 'Command palette',
        terminal: 'Toggle / focus terminal',
    }
    const PLATFORMS: { key: ShortcutPlatform; label: string }[] = [
        { key: 'mac', label: 'macOS' },
        { key: 'win', label: 'Windows' },
    ]
    const recording = ref<{ id: CustomShortcutId; platform: ShortcutPlatform } | null>(null)

    /** One keycap per '+'-separated key, like the shortcuts help sheet ("Ctrl+Shift+↓" → three caps). */
    function keycaps(id: CustomShortcutId, platform: ShortcutPlatform): string[] {
        const combo = ui.getShortcut(id, platform)
        return (platform === 'mac' ? formatComboMac(combo) : formatCombo(combo)).split('+')
    }

    function isCustomized(id: CustomShortcutId, platform: ShortcutPlatform) {
        return !!ui.shortcutOverrides[id]?.[platform]
    }

    /** Clicking the key starts recording; clicking it again while recording cancels. */
    function toggleRecording(id: CustomShortcutId, platform: ShortcutPlatform) {
        recording.value = isRecording(id, platform) ? null : { id, platform }
    }

    function isRecording(id: CustomShortcutId, platform: ShortcutPlatform) {
        return recording.value?.id === id && recording.value.platform === platform
    }

    function onRecordKey(event: KeyboardEvent, id: CustomShortcutId, platform: ShortcutPlatform) {
        event.preventDefault()
        event.stopPropagation()
        if (event.key === 'Escape') {
            recording.value = null
            return
        }
        const combo = eventToCombo(event)
        if (!combo) return
        if (!isValidSyncCombo(combo)) {
            notify('Shortcut must include Ctrl (or Cmd)', 'error')
            return
        }
        if (isReservedCombo(combo, ui.effectiveShortcuts(platform), id)) {
            notify(`${formatCombo(combo)} is already in use on ${platform === 'mac' ? 'macOS' : 'Windows'}`, 'error')
            return
        }
        ui.setShortcut(id, combo, platform)
        recording.value = null
        notify(`${SHORTCUT_LABELS[id]} shortcut (${platform === 'mac' ? 'macOS' : 'Windows'}) saved`, 'success')
    }

    // Capture keys anywhere in the modal while recording (button focus is unreliable after v-if swap).
    function onGlobalRecordKey(event: KeyboardEvent) {
        const current = recording.value
        if (!current) return
        onRecordKey(event, current.id, current.platform)
    }

    watch(recording, current => {
        if (current) window.addEventListener('keydown', onGlobalRecordKey, true)
        else window.removeEventListener('keydown', onGlobalRecordKey, true)
    })
    onBeforeUnmount(() => window.removeEventListener('keydown', onGlobalRecordKey, true))

    async function resetShortcutsToDefaults() {
        const ok = await confirmDialog({
            title: 'Reset shortcuts',
            message: 'Every custom shortcut goes back to its default.',
            confirmLabel: 'Reset',
            tone: 'danger',
            icon: 'reset',
            confirmIcon: 'reset',
        })
        if (!ok) return
        ui.resetShortcuts()
        recording.value = null
        notify('Shortcuts reset to defaults', 'success')
    }

    function openShortcuts() {
        recording.value = null
        repoStore.shortcutsOpen = true
    }
</script>

<template>
    <section class="settings-group">
        <h3 class="settings-group-label">Keyboard shortcuts</h3>
        <div class="settings-card">
            <table class="settings-shortcut-table">
                <thead>
                    <tr>
                        <th scope="col">Action</th>
                        <th
                            v-for="platform in PLATFORMS"
                            :key="platform.key"
                            scope="col">
                            {{ platform.label }}
                        </th>
                    </tr>
                </thead>
                <tbody>
                    <tr
                        v-for="id in CUSTOM_SHORTCUT_IDS"
                        :key="id">
                        <th scope="row">{{ SHORTCUT_LABELS[id] }}</th>
                        <td
                            v-for="platform in PLATFORMS"
                            :key="platform.key">
                            <button
                                type="button"
                                class="settings-shortcut-key"
                                :class="{ recording: isRecording(id, platform.key) }"
                                :title="
                                    isRecording(id, platform.key)
                                        ? 'Press keys, Esc to cancel'
                                        : `Change ${SHORTCUT_LABELS[id]} shortcut (${platform.label})`
                                "
                                @click="toggleRecording(id, platform.key)">
                                <template v-if="isRecording(id, platform.key)">Press keys…</template>
                                <template v-else>
                                    <kbd
                                        v-for="(cap, index) in keycaps(id, platform.key)"
                                        :key="index"
                                        >{{ cap }}</kbd
                                    >
                                    <span
                                        v-if="isCustomized(id, platform.key)"
                                        class="settings-shortcut-custom"
                                        >custom</span
                                    >
                                    <i-lucide-pencil
                                        class="settings-shortcut-edit"
                                        width="12"
                                        height="12"
                                        aria-hidden="true" />
                                </template>
                            </button>
                        </td>
                    </tr>
                </tbody>
            </table>
        </div>
        <p class="settings-group-hint">
            Duplicates are rejected per platform. Command palette also opens with double-Shift (fixed); fixed combos such as zoom, Ctrl+W and
            the terminal tab keys are listed in the shortcuts sheet.
        </p>
    </section>

    <div class="settings-footer">
        <button
            class="btn"
            title="Show the keyboard shortcuts list (?)"
            @click="openShortcuts()">
            <i-lucide-keyboard
                width="13"
                height="13" />
            All shortcuts
            <kbd>?</kbd>
        </button>
        <span class="spacer" />
        <button
            class="btn settings-reset-btn"
            title="Reset all custom shortcuts to defaults"
            @click="resetShortcutsToDefaults()">
            <i-lucide-rotate-ccw
                width="13"
                height="13" />
            Reset shortcuts
        </button>
    </div>
</template>
