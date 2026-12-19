<script setup lang="ts">
    import { computed, useTemplateRef, type Component } from 'vue'
    import ILucideArrowDownUp from '~icons/lucide/arrow-down-up'
    import ILucideCommand from '~icons/lucide/command'
    import ILucideFolderGit2 from '~icons/lucide/folder-git-2'
    import ILucideMaximize from '~icons/lucide/maximize'
    import ICodiconTerminal from '~icons/codicon/terminal'

    import { useRepoStore } from '../stores/repo'
    import { useUiStore } from '../stores/ui'
    import { useModalA11y } from '../utils/modalA11y'
    import {
        CUSTOM_SHORTCUT_IDS,
        SHORTCUTS,
        SHORTCUT_GROUPS,
        currentPlatform,
        formatCombo,
        formatComboMac,
        SYNC_SHORTCUT_ALIASES,
        type CustomShortcutId,
        type ShortcutGroupId,
    } from '../utils/shortcuts'
    import CloseXIcon from './CloseXIcon.vue'

    const emit = defineEmits<{ (e: 'close'): void }>()
    const dialog = useTemplateRef<HTMLElement>('dialog')

    useModalA11y({
        active: () => true,
        container: dialog,
        onClose: () => emit('close'),
    })

    const ui = useUiStore()
    const repoStore = useRepoStore()
    /** The help sheet only shows the platform the app is running on — the other column was pure noise. */
    const platform = currentPlatform()
    const platformLabel = platform === 'mac' ? 'macOS' : 'Windows'
    const formatComboFor = platform === 'mac' ? formatComboMac : formatCombo

    /** Each card's round icon chip, its accent token, and the scope note for groups whose keys only act in one place. */
    const GROUP_LOOK: Record<ShortcutGroupId, { icon: Component; color: string; hint?: string }> = {
        sync: { icon: ILucideArrowDownUp, color: 'var(--green)' },
        repo: { icon: ILucideFolderGit2, color: 'var(--blue)' },
        terminal: {
            icon: ICodiconTerminal,
            color: 'var(--teal)',
            hint: 'Everything below New tab works while the panel has focus. Alt+Shift+arrows move between split panes.',
        },
        views: { icon: ILucideMaximize, color: 'var(--purple)', hint: 'Fullscreen acts on the overlay on top.' },
        general: { icon: ILucideCommand, color: 'var(--orange)' },
    }

    /** Two balanced columns: Sync + Terminal on the left, Repository + Views + General on the right. */
    const COLUMN_GROUPS: ShortcutGroupId[][] = [
        ['sync', 'terminal'],
        ['repo', 'views', 'general'],
    ]

    function isCustomizable(id: string): id is CustomShortcutId {
        return (CUSTOM_SHORTCUT_IDS as string[]).includes(id)
    }

    /** One keycap per '+'-separated key, so long combos stay readable ("Ctrl+Shift+Tab" → three caps). */
    function keycaps(combo: string): string[] {
        return formatComboFor(combo).split('+')
    }

    /** Effective combos for one row: the customized value on this platform, plus double-Shift for the palette and the fixed sync aliases. */
    function shortcutCombos(id: string): string[] {
        if (!isCustomizable(id)) return SHORTCUTS.find(shortcut => shortcut.id === id)![platform]
        const combos = [ui.getShortcut(id, platform)]
        if (id === 'commandPalette') combos.push('Shift+Shift')
        if (id === 'fetch' || id === 'pull' || id === 'push') combos.push(SYNC_SHORTCUT_ALIASES[id])
        return combos
    }

    function isCustomized(id: string): boolean {
        return isCustomizable(id) && !!ui.shortcutOverrides[id]?.[platform]
    }

    const columns = computed(() =>
        COLUMN_GROUPS.map(groupIds =>
            groupIds.map(id => {
                const items = SHORTCUTS.filter(shortcut => shortcut.group === id && shortcut[platform].length > 0).map(shortcut => ({
                    id: shortcut.id,
                    label: shortcut.label,
                    custom: isCustomized(shortcut.id),
                    combos: shortcutCombos(shortcut.id).map(keycaps),
                }))
                return { ...SHORTCUT_GROUPS.find(group => group.id === id)!, ...GROUP_LOOK[id], items }
            })
        )
    )

    const hasCustomized = computed(() => CUSTOM_SHORTCUT_IDS.some(isCustomized))

    /** Settings' Shortcuts tab is where combos change; an already-open Settings modal follows the one-shot `toolsTab`. */
    function editInSettings() {
        repoStore.toolsTab = 'shortcuts'
        repoStore.toolsOpen = true
        emit('close')
    }
</script>

<template>
    <div class="modal-overlay">
        <div
            ref="dialog"
            class="rebase-modal shortcuts-modal"
            role="dialog"
            aria-modal="true"
            aria-labelledby="shortcuts-modal-title"
            tabindex="-1">
            <div class="rebase-modal-header">
                <strong id="shortcuts-modal-title">Keyboard shortcuts</strong>
                <span class="shortcuts-platform">{{ platformLabel }}</span>
                <span class="spacer" />
                <button
                    class="icon-btn danger commit-close-btn"
                    title="Close"
                    aria-label="Close"
                    @click="emit('close')">
                    <CloseXIcon />
                </button>
            </div>
            <div class="shortcuts-modal-body">
                <div class="shortcuts-columns">
                    <div
                        v-for="(column, columnIndex) in columns"
                        :key="columnIndex"
                        class="shortcuts-column">
                        <section
                            v-for="group in column"
                            :key="group.id"
                            class="shortcuts-group"
                            :style="{ '--group-color': group.color }"
                            :aria-labelledby="`shortcuts-group-${group.id}`">
                            <div class="shortcuts-group-head">
                                <span
                                    class="shortcuts-group-chip"
                                    aria-hidden="true">
                                    <component
                                        :is="group.icon"
                                        width="14"
                                        height="14" />
                                </span>
                                <h3
                                    :id="`shortcuts-group-${group.id}`"
                                    class="shortcuts-group-title">
                                    {{ group.title }}
                                </h3>
                                <span class="shortcuts-group-count">{{ group.items.length }}</span>
                            </div>
                            <p
                                v-if="group.hint"
                                class="shortcuts-group-hint">
                                {{ group.hint }}
                            </p>
                            <div
                                v-for="shortcut in group.items"
                                :key="shortcut.id"
                                class="shortcuts-row">
                                <span class="shortcuts-label">{{ shortcut.label }}</span>
                                <span
                                    v-if="shortcut.custom"
                                    class="shortcuts-custom-dot"
                                    title="Customized" />
                                <span class="shortcuts-keys">
                                    <template
                                        v-for="(combo, comboIndex) in shortcut.combos"
                                        :key="comboIndex">
                                        <span
                                            v-if="comboIndex"
                                            class="shortcut-or"
                                            >or</span
                                        >
                                        <span class="shortcut-combo">
                                            <kbd
                                                v-for="(part, partIndex) in combo"
                                                :key="partIndex"
                                                >{{ part }}</kbd
                                            >
                                        </span>
                                    </template>
                                </span>
                            </div>
                        </section>
                    </div>
                </div>
            </div>
            <div class="shortcuts-footer">
                <span
                    v-if="hasCustomized"
                    class="shortcuts-legend">
                    <span class="shortcuts-custom-dot" />
                    customized
                </span>
                <span
                    v-if="platform === 'mac'"
                    class="shortcuts-legend"
                    >⌘ works alongside Ctrl.</span
                >
                <span class="spacer" />
                <button
                    class="btn"
                    @click="editInSettings()">
                    Edit in Settings
                </button>
                <button
                    class="btn primary"
                    @click="emit('close')">
                    Done
                </button>
            </div>
        </div>
    </div>
</template>
