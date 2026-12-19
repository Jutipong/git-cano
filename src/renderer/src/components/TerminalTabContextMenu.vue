<script setup lang="ts">
    import { onBeforeUnmount, onMounted, ref } from 'vue'
    import Columns2 from '~icons/lucide/columns2'
    import Minimize2 from '~icons/lucide/minimize-2'
    import Pencil from '~icons/lucide/pencil'
    import Terminal from '~icons/lucide/terminal'
    import Trash2 from '~icons/lucide/trash2'
    import Ungroup from '~icons/lucide/ungroup'

    import { useMenuKeyboard } from '../utils/menuKeyboard'
    import MenuHeader from './MenuHeader.vue'

    export type TerminalMenuTarget =
        | { kind: 'group'; groupId: string }
        | { kind: 'tab'; tabId: string }
        | { kind: 'pane'; terminalId: string; groupId: string }

    export interface TerminalMenuState {
        x: number
        y: number
        target: TerminalMenuTarget
        label: string
        subtitle: string
    }

    const props = defineProps<{ menu: TerminalMenuState | null }>()
    const emit = defineEmits<{
        (e: 'close'): void
        (e: 'rename', target: TerminalMenuTarget): void
        (e: 'remove', terminalId: string): void
        (e: 'dissolve', groupId: string): void
        (e: 'close-tab', tabId: string): void
        (e: 'close-group', groupId: string): void
    }>()
    const root = ref<HTMLElement | null>(null)

    useMenuKeyboard({
        active: () => !!props.menu,
        container: root,
        onClose: () => emit('close'),
    })

    function onDocMouseDown(event: MouseEvent) {
        if (props.menu && root.value && !root.value.contains(event.target as Node)) emit('close')
    }

    onMounted(() => document.addEventListener('mousedown', onDocMouseDown))
    onBeforeUnmount(() => document.removeEventListener('mousedown', onDocMouseDown))

    type MenuAction = 'rename' | 'remove' | 'dissolve' | 'closeTab' | 'closeGroup'

    function act(kind: MenuAction) {
        const menu = props.menu
        if (!menu) return
        const target = menu.target
        emit('close')
        if (kind === 'rename') emit('rename', target)
        else if (kind === 'remove') {
            if (target.kind === 'pane') emit('remove', target.terminalId)
        } else if (kind === 'dissolve') {
            if (target.kind === 'pane' || target.kind === 'group') emit('dissolve', target.groupId)
        } else if (kind === 'closeTab') {
            if (target.kind === 'tab') emit('close-tab', target.tabId)
            else if (target.kind === 'pane') emit('close-tab', target.terminalId)
        } else if (target.kind === 'group') emit('close-group', target.groupId)
    }

    function menuStyle() {
        if (!props.menu) return {}
        const height = props.menu.target.kind === 'pane' ? 300 : props.menu.target.kind === 'group' ? 230 : 180
        return {
            left: `${Math.max(8, Math.min(props.menu.x, window.innerWidth - 300))}px`,
            top: `${Math.max(8, Math.min(props.menu.y, window.innerHeight - height))}px`,
        }
    }
</script>

<template>
    <Teleport to="body">
        <div
            v-if="menu"
            ref="root"
            class="terminal-tab-menu ctx-menu"
            role="menu"
            :style="menuStyle()">
            <MenuHeader
                :tone="menu.target.kind === 'group' ? 'purple' : 'accent'"
                :title="menu.label"
                :subtitle="menu.subtitle">
                <Columns2
                    v-if="menu.target.kind === 'group'"
                    width="15"
                    height="15" />
                <Terminal
                    v-else
                    width="15"
                    height="15" />
            </MenuHeader>
            <button
                class="terminal-tab-menu-item ctx-item"
                @click="act('rename')">
                <Pencil
                    class="ctx-ic"
                    width="14"
                    height="14" />
                <span class="ctx-text">{{ menu.target.kind === 'pane' ? 'Rename terminal' : 'Rename' }}</span>
            </button>
            <button
                v-if="menu.target.kind === 'pane'"
                class="terminal-tab-menu-item ctx-item"
                @click="act('remove')">
                <Minimize2
                    class="ctx-ic"
                    width="14"
                    height="14" />
                <span class="ctx-text">Remove from split</span>
            </button>
            <button
                v-if="menu.target.kind === 'pane' || menu.target.kind === 'group'"
                class="terminal-tab-menu-item ctx-item"
                @click="act('dissolve')">
                <Ungroup
                    class="ctx-ic"
                    width="14"
                    height="14" />
                <span class="ctx-text">Remove from split all</span>
            </button>
            <div class="ctx-danger">
                <button
                    class="terminal-tab-menu-item ctx-item danger"
                    @click="act(menu.target.kind === 'group' ? 'closeGroup' : 'closeTab')">
                    <Trash2
                        class="ctx-ic"
                        width="14"
                        height="14" />
                    <span class="ctx-text">{{ menu.target.kind === 'group' ? 'Close group' : 'Close terminal' }}</span>
                </button>
            </div>
        </div>
    </Teleport>
</template>
