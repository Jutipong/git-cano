<script setup lang="ts">
    import { onBeforeUnmount, onMounted, ref, type FunctionalComponent } from 'vue'
    import TerminalIcon from '~icons/codicon/terminal'
    import Folder from '~icons/codicon/folder'
    import CloudDownload from '~icons/codicon/cloud-download'
    import Rider from '~icons/devicon/rider'
    import VisualStudio from '~icons/devicon/visualstudio'
    import VisualStudioCode from '~icons/devicon/vscode'
    import CircleCheck from '~icons/lucide/circle-check'
    import Copy from '~icons/lucide/copy'
    import Crosshair from '~icons/lucide/crosshair'
    import GitBranch from '~icons/lucide/git-branch'
    import Globe from '~icons/lucide/globe'
    import Pencil from '~icons/lucide/pencil'
    import Trash2 from '~icons/lucide/trash2'
    import Zap from '~icons/lucide/zap'
    import Kiro from '~icons/thesvg-color/kiro'

    import { useMenuKeyboard } from '../utils/menuKeyboard'
    import MenuHeader from './MenuHeader.vue'

    import type { MenuHeaderInfo, MenuItem } from '@shared/types'

    export interface MenuState {
        x: number
        y: number
        items: MenuItem[]
        header?: MenuHeaderInfo
        /** Optional fixed width in px — toolbar dropdowns stretch to the pill group width */
        width?: number
    }

    const props = defineProps<{ menu: MenuState | null }>()
    const emit = defineEmits<{ (e: 'close'): void }>()
    const root = ref<HTMLElement | null>(null)

    useMenuKeyboard({
        active: () => !!props.menu,
        container: root,
        onClose: () => emit('close'),
    })

    const ICONS: Record<string, FunctionalComponent> = {
        'circle-check': CircleCheck,
        crosshair: Crosshair,
        'git-branch': GitBranch,
        globe: Globe,
        zap: Zap,
        pencil: Pencil,
        copy: Copy,
        folder: Folder,
        'folder-git': CloudDownload,
        terminal: TerminalIcon,
        vscode: VisualStudioCode,
        kiro: Kiro,
        rider: Rider,
        visualstudio: VisualStudio,
        trash: Trash2,
    }
    /** Full-colour marks keep their own colours, so they get a little more room in the icon circle. */
    const BRAND_ICONS = new Set(['folder', 'vscode', 'kiro', 'rider', 'visualstudio'])

    function onDocMouseDown(event: MouseEvent) {
        if (props.menu && root.value && !root.value.contains(event.target as Node)) emit('close')
    }
    onMounted(() => document.addEventListener('mousedown', onDocMouseDown))
    onBeforeUnmount(() => document.removeEventListener('mousedown', onDocMouseDown))

    function menuStyle() {
        if (!props.menu) return {}
        // Rows are 30px; the header and section labels add roughly another row each.
        const extraRows = (props.menu.header ? 2 : 0) + props.menu.items.filter(item => item.section).length
        return {
            left: `${Math.min(props.menu.x, window.innerWidth - 350)}px`,
            top: `${Math.max(8, Math.min(props.menu.y, window.innerHeight - (props.menu.items.length + extraRows + 1) * 30))}px`,
            ...(props.menu.width ? { width: `${props.menu.width}px` } : {}),
        }
    }
</script>

<template>
    <!-- Teleported: fixed menus must escape clipping ancestors (mini sidebar's clip-path reveal). -->
    <Teleport to="body">
        <div
            v-if="menu"
            ref="root"
            class="context-menu ctx-menu"
            role="menu"
            :style="menuStyle()">
            <MenuHeader
                v-if="menu.header"
                :tone="menu.header.tone"
                :title="menu.header.title"
                :subtitle="menu.header.subtitle">
                <component
                    :is="ICONS[menu.header.icon]"
                    width="15"
                    height="15" />
            </MenuHeader>
            <template
                v-for="(item, index) in menu.items"
                :key="index">
                <div
                    v-if="item.section"
                    class="ctx-label"
                    :class="{ 'ctx-danger': item.danger }">
                    {{ item.section }}
                </div>
                <div
                    v-else-if="item.separatorBefore"
                    class="context-menu-separator ctx-sep" />
                <button
                    class="context-menu-item ctx-item"
                    :class="[item.tone, { danger: item.danger, accent: item.accent, 'has-desc': !!item.description }]"
                    @click="
                        () => {
                            emit('close')
                            item.action?.()
                        }
                    ">
                    <component
                        :is="ICONS[item.icon]"
                        v-if="item.icon && ICONS[item.icon]"
                        class="menu-ic ctx-ic"
                        :class="[`menu-ic-${item.icon}`, { brand: BRAND_ICONS.has(item.icon) }]"
                        width="14"
                        height="14" />
                    <span class="ctx-text">
                        {{ item.label }}
                        <span
                            v-if="item.description"
                            class="ctx-desc">
                            {{ item.description }}
                        </span>
                    </span>
                    <span
                        v-if="item.hint"
                        class="ctx-hint"
                        aria-hidden="true">
                        {{ item.hint }}
                    </span>
                </button>
            </template>
        </div>
    </Teleport>
</template>
