<script setup lang="ts">
    import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
    import Check from '~icons/lucide/check'
    import Palette from '~icons/lucide/palette'
    import X from '~icons/lucide/x'

    import { REPO_TAB_COLOR_OPTIONS } from '../stores/ui'
    import { useMenuKeyboard } from '../utils/menuKeyboard'
    import MenuHeader from './MenuHeader.vue'
    import TerminalCountIcon from './TerminalCountIcon.vue'

    export interface RepoTabMenuState {
        x: number
        y: number
        path: string
        name: string
        color: string | null
        terminalCount: number
    }

    const props = defineProps<{ menu: RepoTabMenuState | null }>()
    const emit = defineEmits<{
        (e: 'close'): void
        (e: 'selectColor', color: string | null): void
        (e: 'killTerminals', path: string): void
    }>()
    const root = ref<HTMLElement | null>(null)

    useMenuKeyboard({
        active: () => !!props.menu,
        container: root,
        onClose: () => emit('close'),
    })

    const HEX_RE = /^#[0-9a-f]{6}$/i
    const currentColor = computed(() => props.menu?.color?.toLowerCase() ?? null)
    const pickerValue = computed(() => {
        const color = currentColor.value
        return color && HEX_RE.test(color) ? color : '#ffffff'
    })

    /** Swatch under the pointer (or keyboard focus): the caption under the grid names it instead of the pick. */
    const previewHex = ref<string | null>(null)
    watch(
        () => props.menu,
        () => (previewHex.value = null)
    )

    const caption = computed(() => {
        const hex = previewHex.value ?? currentColor.value
        if (!hex) return { name: 'No color', hex: '' }
        const option = REPO_TAB_COLOR_OPTIONS.find(item => item.hex === hex)
        return { name: option?.label ?? 'Custom', hex: hex.toUpperCase() }
    })

    // White vanishes on the light swatches (yellow, lime, rose…), so those get a dark check.
    function isLightSwatch(hex: string) {
        const value = parseInt(hex.slice(1), 16)
        const red = value >> 16
        const green = (value >> 8) & 255
        const blue = value & 255
        return (0.299 * red + 0.587 * green + 0.114 * blue) / 255 > 0.6
    }

    function onDocMouseDown(event: MouseEvent) {
        if (props.menu && root.value && !root.value.contains(event.target as Node)) emit('close')
    }

    onMounted(() => document.addEventListener('mousedown', onDocMouseDown))
    onBeforeUnmount(() => document.removeEventListener('mousedown', onDocMouseDown))

    function menuStyle() {
        if (!props.menu) return {}
        return {
            left: `${Math.max(8, Math.min(props.menu.x, window.innerWidth - 258))}px`,
            top: `${Math.max(8, Math.min(props.menu.y, window.innerHeight - 290))}px`,
        }
    }

    function selectColor(color: string | null) {
        emit('selectColor', color)
        emit('close')
    }

    function killTerminals() {
        const path = props.menu?.path
        if (!path) return
        emit('killTerminals', path)
        emit('close')
    }

    function onPickerInput(event: Event) {
        emit('selectColor', (event.target as HTMLInputElement).value)
    }
</script>

<template>
    <div
        v-if="menu"
        ref="root"
        class="repo-tab-menu ctx-menu"
        role="menu"
        :style="menuStyle()">
        <MenuHeader
            :title="menu.name"
            subtitle="Tab color"
            :style="currentColor ? { '--tone': currentColor } : undefined">
            <Palette
                width="15"
                height="15" />
        </MenuHeader>
        <div class="repo-tab-color-grid">
            <button
                v-for="option in REPO_TAB_COLOR_OPTIONS"
                :key="option.value"
                type="button"
                class="repo-tab-color-option"
                :class="{ active: currentColor === option.hex, 'light-swatch': isLightSwatch(option.hex) }"
                :style="{ '--swatch': option.hex }"
                :title="option.label"
                :aria-label="option.label"
                @mouseenter="previewHex = option.hex"
                @mouseleave="previewHex = null"
                @focus="previewHex = option.hex"
                @blur="previewHex = null"
                @click="selectColor(option.hex)">
                <Check
                    v-if="currentColor === option.hex"
                    class="repo-tab-color-check"
                    width="12"
                    height="12" />
            </button>
        </div>
        <div
            class="repo-tab-color-caption"
            aria-hidden="true">
            <span>{{ caption.name }}</span>
            <span class="repo-tab-color-caption-hex">{{ caption.hex }}</span>
        </div>
        <div class="ctx-sep" />
        <label class="repo-tab-color-custom ctx-item">
            <span class="ctx-ic repo-tab-color-rainbow" />
            <span class="ctx-text">Custom color…</span>
            <input
                type="color"
                class="repo-tab-color-picker"
                :value="pickerValue"
                aria-label="Custom color"
                @input="onPickerInput"
                @change="emit('close')" />
        </label>
        <button
            type="button"
            class="repo-tab-menu-clear ctx-item"
            :class="{ active: !menu.color }"
            @click="selectColor(null)">
            <X
                class="ctx-ic"
                width="14"
                height="14" />
            <span class="ctx-text">Clear color</span>
        </button>
        <div
            v-if="menu.terminalCount"
            class="ctx-danger">
            <button
                type="button"
                class="repo-tab-menu-action ctx-item danger"
                :title="`Kill every terminal of ${menu.name}`"
                @click="killTerminals()">
                <span class="ctx-ic repo-tab-menu-action-ic">
                    <TerminalCountIcon :count="menu.terminalCount" />
                </span>
                <span class="ctx-text">Kill all terminals</span>
            </button>
        </div>
    </div>
</template>
