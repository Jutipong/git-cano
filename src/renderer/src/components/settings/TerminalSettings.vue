<script setup lang="ts">
    import { computed, inject, onMounted, ref } from 'vue'
    import ILucideCheck from '~icons/lucide/check'
    import ILucideRotateCcw from '~icons/lucide/rotate-ccw'

    import {
        useUiStore,
        DEFAULT_TERMINAL_FONT_FAMILY,
        TERMINAL_FONT_FAMILY_PRESETS,
        TERMINAL_FONT_PRESET_GROUPS,
        TERMINAL_FONT_SIZE_OPTIONS,
        TERMINAL_MAX_TABS_OPTIONS,
    } from '../../stores/ui'
    import { confirmDialog } from '../../utils/confirm'
    import { isWindows } from '../../utils/shortcuts'
    import { TERMINAL_BACKGROUND_OPTIONS } from '../../utils/terminalSchemes'
    import {
        buildTerminalFontFamily,
        isFontInstalled,
        primaryFontFamily,
        resolveTerminalFontFamily,
        terminalFontPx,
    } from '../../utils/terminalFont'

    import type { ToastKind } from '../../stores/uiTransient'
    import type { TerminalShell } from '@shared/types'

    const notify = inject<(m: string, t?: ToastKind) => void>('notify', () => {})
    const ui = useUiStore()

    /** Terminal → its own text size, deliberately independent of the UI font size. */
    const TERMINAL_FONT_OPTIONS = TERMINAL_FONT_SIZE_OPTIONS.map(value => ({ value, label: `${value}` }))
    /**
     * Shell choices — PowerShell 7 is the default, and the resolver in `main/terminal.ts` falls back to Command Prompt on machines where
     * pwsh is not installed. Hidden off Windows, following the repo's rule for Windows-only settings (elsewhere the terminal always uses
     * `$SHELL`).
     */
    const TERMINAL_SHELL_OPTIONS: { value: TerminalShell; label: string }[] = [
        { value: 'cmd', label: 'Command Prompt' },
        { value: 'powershell', label: 'Windows PowerShell' },
        { value: 'pwsh', label: 'PowerShell 7' },
    ]
    /** Panel width picker: `false` floats over Sidebar + Graph, `true` spans the whole window. */
    const WIDTH_OPTIONS: { value: boolean; label: string }[] = [
        { value: false, label: 'Sidebar + Graph' },
        { value: true, label: 'Full window' },
    ]

    /**
     * Terminal → font family preset chips + custom input. The input mirrors the stored stack's primary family; it commits on Enter/blur and
     * reverts on Esc or tab switch.
     */
    const terminalFontInput = ref(primaryFontFamily(ui.terminalFontFamily))
    const terminalFontPrimary = computed(() => primaryFontFamily(ui.terminalFontFamily))
    const terminalFontMissing = computed(() => !isFontInstalled(terminalFontPrimary.value))
    /** Per-preset installation state, so every chip can show an installed/missing dot (checked once per settings visit). */
    const presetInstalled = computed(() => new Map(TERMINAL_FONT_FAMILY_PRESETS.map(name => [name, isFontInstalled(name)])))
    /** The sample renders with the stack and size the terminal itself would use (same helpers as TerminalView). */
    const previewStyle = computed(() => ({
        fontFamily: resolveTerminalFontFamily(ui.terminalFontFamily, DEFAULT_TERMINAL_FONT_FAMILY),
        fontSize: `${terminalFontPx(ui.terminalFontSize, ui.fontScale)}px`,
    }))
    function syncTerminalFontInput() {
        terminalFontInput.value = terminalFontPrimary.value
    }
    function setTerminalFontPreset(name: string) {
        ui.terminalFontFamily = buildTerminalFontFamily(name, DEFAULT_TERMINAL_FONT_FAMILY)
        terminalFontInput.value = name
    }
    function commitTerminalFontInput() {
        ui.terminalFontFamily = buildTerminalFontFamily(terminalFontInput.value, DEFAULT_TERMINAL_FONT_FAMILY)
        syncTerminalFontInput()
    }
    onMounted(syncTerminalFontInput)

    /** What the picked body scheme does, shown under the label like the other option rows. */
    const backgroundHint = computed(
        () => TERMINAL_BACKGROUND_OPTIONS.find(option => option.value === ui.terminalBackground)?.hint ?? ''
    )

    async function resetTerminal() {
        const ok = await confirmDialog({
            title: 'Reset terminal settings',
            message: 'Terminal options go back to their defaults.',
            confirmLabel: 'Reset',
            tone: 'danger',
            icon: 'reset',
            confirmIcon: 'reset',
        })
        if (!ok) return
        ui.resetTerminal()
        syncTerminalFontInput()
        notify('Terminal settings reset to defaults', 'success')
    }
</script>

<template>
    <section
        v-if="isWindows"
        class="settings-group">
        <h3 class="settings-group-label">Shell <span class="settings-group-note">· Windows only</span></h3>
        <div class="settings-card">
            <div class="settings-row">
                <div class="settings-row-text">
                    <span
                        id="terminal-shell-label"
                        class="settings-row-label"
                        >Shell for new terminals</span
                    >
                    <span
                        v-if="ui.terminalShell === 'pwsh'"
                        class="settings-row-hint"
                        >PowerShell 7 falls back to Command Prompt on machines where it is not installed.</span
                    >
                </div>
                <div
                    class="segmented settings-segmented"
                    role="group"
                    aria-labelledby="terminal-shell-label">
                    <button
                        v-for="option in TERMINAL_SHELL_OPTIONS"
                        :key="option.value"
                        type="button"
                        class="segmented-btn labeled"
                        :class="{ active: ui.terminalShell === option.value }"
                        :aria-pressed="ui.terminalShell === option.value"
                        @click="ui.terminalShell = option.value">
                        {{ option.label }}
                    </button>
                </div>
            </div>
        </div>
    </section>

    <section class="settings-group">
        <h3 class="settings-group-label">Text</h3>
        <div class="settings-card">
            <div class="settings-row">
                <div class="settings-row-text">
                    <span
                        id="terminal-font-size-label"
                        class="settings-row-label"
                        >Font size</span
                    >
                    <span class="settings-row-hint"
                        >Independent of the interface size — the A− / A+ buttons in the panel header change it too, and open terminals
                        follow along.</span
                    >
                </div>
                <div
                    class="segmented settings-segmented"
                    role="group"
                    aria-labelledby="terminal-font-size-label">
                    <button
                        v-for="option in TERMINAL_FONT_OPTIONS"
                        :key="option.value"
                        type="button"
                        class="segmented-btn labeled"
                        :class="{ active: ui.terminalFontSize === option.value }"
                        :aria-pressed="ui.terminalFontSize === option.value"
                        :title="`${option.value}px`"
                        @click="ui.terminalFontSize = option.value">
                        {{ option.label }}
                    </button>
                </div>
            </div>
            <div class="settings-row stack">
                <span
                    id="terminal-font-family-label"
                    class="settings-row-label"
                    >Font family</span
                >
                <div class="settings-font-groups">
                    <div
                        v-for="group in TERMINAL_FONT_PRESET_GROUPS"
                        :key="group.label"
                        class="settings-font-group"
                        role="group"
                        :aria-label="`${group.label} fonts`">
                        <span class="settings-font-group-label">{{ group.label }}</span>
                        <button
                            v-for="name in group.presets"
                            :key="name"
                            type="button"
                            class="settings-font-chip"
                            :class="{ active: terminalFontPrimary === name }"
                            :aria-pressed="terminalFontPrimary === name"
                            :title="presetInstalled.get(name) ? 'Installed' : 'Not installed'"
                            @click="setTerminalFontPreset(name)">
                            <span
                                class="font-state-dot"
                                :class="presetInstalled.get(name) ? 'installed' : 'missing'"
                                aria-hidden="true" />
                            {{ name }}
                        </button>
                    </div>
                </div>
                <div class="ai-token-row">
                    <input
                        v-model="terminalFontInput"
                        type="text"
                        placeholder="e.g. Fira Code"
                        aria-label="Custom font (must be installed on this machine)"
                        autocomplete="off"
                        spellcheck="false"
                        @keydown.enter.prevent="commitTerminalFontInput"
                        @keydown.esc.stop="syncTerminalFontInput"
                        @blur="commitTerminalFontInput" />
                    <span
                        class="settings-font-state"
                        :class="terminalFontMissing ? 'missing' : 'installed'">
                        <span
                            class="font-state-dot"
                            :class="terminalFontMissing ? 'missing' : 'installed'"
                            aria-hidden="true" />
                        {{ terminalFontMissing ? 'Font not installed — using default.' : 'Installed' }}
                    </span>
                </div>
                <div
                    class="settings-terminal-preview"
                    :style="previewStyle"
                    aria-hidden="true">
                    <span class="settings-terminal-preview-prompt">PS D:\code\git-cano&gt;</span> git status<br />
                    On branch <span class="settings-terminal-preview-branch">main</span> · ภาษาไทย น้ำ ที่ จำ<br />
                    <span class="settings-terminal-preview-modified">modified:</span> src/renderer/src/App.vue
                </div>
            </div>
        </div>
    </section>

    <section class="settings-group">
        <h3 class="settings-group-label">Appearance</h3>
        <div class="settings-card">
            <div class="settings-row">
                <div class="settings-row-text">
                    <span
                        id="terminal-background-label"
                        class="settings-row-label"
                        >Background</span
                    >
                    <span class="settings-row-hint">{{ backgroundHint }}</span>
                </div>
                <div
                    class="segmented settings-segmented"
                    role="group"
                    aria-labelledby="terminal-background-label">
                    <button
                        v-for="option in TERMINAL_BACKGROUND_OPTIONS"
                        :key="option.value"
                        type="button"
                        class="segmented-btn labeled"
                        :class="{ active: ui.terminalBackground === option.value }"
                        :aria-pressed="ui.terminalBackground === option.value"
                        @click="ui.terminalBackground = option.value">
                        {{ option.label }}
                    </button>
                </div>
            </div>
            <div
                v-if="ui.terminalBackground === 'custom'"
                class="settings-row">
                <div class="settings-row-text">
                    <span
                        id="terminal-background-color-label"
                        class="settings-row-label"
                        >Background colour</span
                    >
                    <span class="settings-row-hint">Text and cursor follow it — a light colour gets dark ink. Open terminals update as you
                        pick.</span>
                </div>
                <div class="settings-color-field">
                    <input
                        v-model="ui.terminalBackgroundColor"
                        type="color"
                        aria-labelledby="terminal-background-color-label" />
                    <code>{{ ui.terminalBackgroundColor }}</code>
                </div>
            </div>
        </div>
    </section>

    <section class="settings-group">
        <h3 class="settings-group-label">Panel</h3>
        <div class="settings-card">
            <div class="settings-row">
                <div class="settings-row-text">
                    <span
                        id="terminal-max-tabs-label"
                        class="settings-row-label"
                        >Maximum tabs per repo</span
                    >
                    <span class="settings-row-hint"
                        >Each tab runs its own shell process. Lowering the limit keeps open shells running — it only stops new ones.</span
                    >
                </div>
                <div
                    class="segmented settings-segmented"
                    role="group"
                    aria-labelledby="terminal-max-tabs-label">
                    <button
                        v-for="value in TERMINAL_MAX_TABS_OPTIONS"
                        :key="value"
                        type="button"
                        class="segmented-btn labeled"
                        :class="{ active: ui.terminalMaxTabs === value }"
                        :aria-pressed="ui.terminalMaxTabs === value"
                        @click="ui.terminalMaxTabs = value">
                        {{ value }}
                    </button>
                </div>
            </div>
            <div class="settings-row">
                <div class="settings-row-text">
                    <span
                        id="terminal-width-label"
                        class="settings-row-label"
                        >Panel width</span
                    >
                    <span class="settings-row-hint"
                        >Full window also lets the maximized panel (Alt+Enter) cover the repo tab bar; otherwise it stays below the tab bar,
                        clear of the Changes pane.</span
                    >
                </div>
                <div
                    class="settings-layout-pick"
                    role="group"
                    aria-labelledby="terminal-width-label">
                    <button
                        v-for="option in WIDTH_OPTIONS"
                        :key="option.label"
                        type="button"
                        class="settings-layout-card"
                        :class="{ active: ui.terminalFullWidth === option.value }"
                        :aria-pressed="ui.terminalFullWidth === option.value"
                        @click="ui.terminalFullWidth = option.value">
                        <span
                            class="settings-layout-art"
                            :class="{ full: option.value }"
                            aria-hidden="true">
                            <span />
                            <span />
                            <span />
                            <span class="settings-layout-terminal" />
                        </span>
                        {{ option.label }}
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
            title="Restore terminal settings to defaults"
            @click="resetTerminal()">
            <i-lucide-rotate-ccw
                width="13"
                height="13" />
            Reset terminal
        </button>
    </div>
</template>
