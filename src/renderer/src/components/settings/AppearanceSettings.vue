<script setup lang="ts">
    import { computed, inject } from 'vue'
    import ILucideCheck from '~icons/lucide/check'
    import Moon from '~icons/lucide/moon'
    import ILucideRotateCcw from '~icons/lucide/rotate-ccw'
    import Sun from '~icons/lucide/sun'

    import { FONT_SIZE_OPTIONS, useUiStore, type ThemeOption } from '../../stores/ui'
    import { confirmDialog } from '../../utils/confirm'
    import { isFontInstalled } from '../../utils/terminalFont'

    import type { ToastKind } from '../../stores/uiTransient'

    const notify = inject<(m: string, t?: ToastKind) => void>('notify', () => {})
    const ui = useUiStore()

    /** Appearance → Font size segments (px labels). */
    const FONT_OPTIONS = FONT_SIZE_OPTIONS.map(value => ({ value, label: `${value}px` }))
    /**
     * Appearance → Font family: the interface font is its own setting, separate from the terminal's. Default keeps the theme's `--font-ui`
     * stack; OpenMono Nerd (the terminal cut) is the one opt-in face and falls back to the default when it is not installed.
     */
    const FONT_FAMILY_OPTIONS = [
        { value: '', label: 'Default' },
        { value: 'OpenMono Nerd', label: 'OpenMono Nerd' },
    ]
    const uiFontHint = computed(() => {
        if (ui.uiFontFamily === 'OpenMono Nerd' && !isFontInstalled('OpenMono Nerd')) {
            return 'OpenMono Nerd is not installed — the interface falls back to the default font.'
        }
        return 'Interface text only — the terminal keeps its own font in Settings → Terminal.'
    })
    const themeIcon = (option: ThemeOption) => (option.icon === 'sun' ? Sun : Moon)
    /** Dark themes fill the top row of the grid, light themes the bottom one. */
    const themeCards = [...ui.themeOptions.filter(option => option.kind === 'dark'), ...ui.themeOptions.filter(option => option.kind === 'light')]

    async function resetAppearance() {
        const ok = await confirmDialog({
            title: 'Reset appearance settings',
            message: 'Appearance options go back to their defaults.',
            confirmLabel: 'Reset',
            tone: 'danger',
            icon: 'reset',
            confirmIcon: 'reset',
        })
        if (!ok) return
        ui.resetAppearance()
        notify('Appearance reset to defaults', 'success')
    }
</script>

<template>
    <section class="settings-group">
        <h3
            id="theme-label"
            class="settings-group-label">
            Theme
        </h3>
        <div class="settings-card">
            <div
                class="settings-theme-grid"
                role="group"
                aria-labelledby="theme-label">
                <button
                    v-for="option in themeCards"
                    :key="option.value"
                    type="button"
                    class="settings-theme-card"
                    :class="{ active: ui.theme === option.value }"
                    :aria-pressed="ui.theme === option.value"
                    :title="option.description"
                    @click="ui.setTheme(option.value)">
                    <!-- data-theme-preview pulls that theme's own tokens (styles.css), so the swatch needs no colours of its own. -->
                    <span
                        class="settings-theme-preview"
                        :data-theme-preview="option.value"
                        aria-hidden="true">
                        <span class="settings-theme-preview-side" />
                        <span class="settings-theme-preview-main">
                            <span class="settings-theme-preview-accent" />
                            <span class="settings-theme-preview-line" />
                            <span class="settings-theme-preview-line short" />
                        </span>
                    </span>
                    <span class="settings-theme-name">
                        <component
                            :is="themeIcon(option)"
                            width="13"
                            height="13" />
                        {{ option.label }}
                        <i-lucide-check
                            class="settings-theme-check"
                            width="13"
                            height="13" />
                    </span>
                </button>
            </div>
        </div>
    </section>

    <section class="settings-group">
        <h3 class="settings-group-label">Text</h3>
        <div class="settings-card">
            <div class="settings-row">
                <div class="settings-row-text">
                    <span
                        id="appearance-font-size-label"
                        class="settings-row-label"
                        >Font size</span
                    >
                    <span class="settings-row-hint">Interface text. Zoom stays on Ctrl + − 0 and Ctrl+wheel.</span>
                </div>
                <div
                    class="segmented settings-segmented"
                    role="group"
                    aria-labelledby="appearance-font-size-label">
                    <button
                        v-for="option in FONT_OPTIONS"
                        :key="option.value"
                        type="button"
                        class="segmented-btn labeled"
                        :class="{ active: ui.fontSize === option.value }"
                        :aria-pressed="ui.fontSize === option.value"
                        @click="ui.fontSize = option.value">
                        {{ option.label }}
                    </button>
                </div>
            </div>
            <div class="settings-row">
                <div class="settings-row-text">
                    <span
                        id="appearance-font-family-label"
                        class="settings-row-label"
                        >Font family</span
                    >
                    <span class="settings-row-hint">{{ uiFontHint }}</span>
                </div>
                <div
                    class="segmented settings-segmented"
                    role="group"
                    aria-labelledby="appearance-font-family-label">
                    <button
                        v-for="option in FONT_FAMILY_OPTIONS"
                        :key="option.value"
                        type="button"
                        class="segmented-btn labeled"
                        :class="{ active: ui.uiFontFamily === option.value }"
                        :aria-pressed="ui.uiFontFamily === option.value"
                        @click="ui.uiFontFamily = option.value">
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
            title="Restore appearance settings to defaults"
            @click="resetAppearance()">
            <i-lucide-rotate-ccw
                width="13"
                height="13" />
            Reset appearance
        </button>
    </div>
</template>
