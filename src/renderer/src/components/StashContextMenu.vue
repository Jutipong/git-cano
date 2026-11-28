<script setup lang="ts">
    import { onBeforeUnmount, onMounted, ref } from 'vue'
    import Archive from '~icons/lucide/archive'
    import Download from '~icons/lucide/download'
    import Trash2 from '~icons/lucide/trash2'
    import Zap from '~icons/lucide/zap'

    import { useMenuKeyboard } from '../utils/menuKeyboard'
    import MenuHeader from './MenuHeader.vue'

    import type { StashEntry } from '@shared/types'

    export interface StashMenuState {
        x: number
        y: number
        stash: StashEntry
    }

    const props = defineProps<{ menu: StashMenuState | null }>()
    const emit = defineEmits<{
        (e: 'close'): void
        (e: 'apply', stash: StashEntry): void
        (e: 'pop', stash: StashEntry): void
        (e: 'drop', stash: StashEntry): void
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

    function act(kind: 'apply' | 'pop' | 'drop') {
        const stash = props.menu?.stash
        if (!stash) return
        emit('close')
        if (kind === 'apply') emit('apply', stash)
        else if (kind === 'pop') emit('pop', stash)
        else emit('drop', stash)
    }

    function menuStyle() {
        if (!props.menu) return {}
        return {
            left: `${Math.min(props.menu.x, window.innerWidth - 350)}px`,
            top: `${Math.max(8, Math.min(props.menu.y, window.innerHeight - 230))}px`,
        }
    }
</script>

<template>
    <!-- Teleported: the sidebar clips its subtree in mini mode (clip-path reveal). -->
    <Teleport to="body">
        <div
            v-if="menu"
            ref="root"
            class="stash-menu ctx-menu"
            role="menu"
            :style="menuStyle()">
            <MenuHeader
                tone="purple"
                mono
                :title="`stash@{${menu.stash.index}}`"
                :subtitle="menu.stash.message">
                <Archive
                    width="15"
                    height="15" />
            </MenuHeader>
            <button
                class="stash-menu-item ctx-item green has-desc"
                @click="act('apply')">
                <Download
                    class="ctx-ic"
                    width="14"
                    height="14" />
                <span class="ctx-text">
                    Apply
                    <span class="ctx-desc">Restore the changes, keep the stash</span>
                </span>
            </button>
            <button
                class="stash-menu-item ctx-item blue has-desc"
                @click="act('pop')">
                <Zap
                    class="ctx-ic"
                    width="14"
                    height="14" />
                <span class="ctx-text">
                    Pop
                    <span class="ctx-desc">Restore the changes, then drop the stash</span>
                </span>
            </button>
            <div class="ctx-danger">
                <div class="ctx-label">Danger</div>
                <button
                    class="stash-menu-item ctx-item danger"
                    @click="act('drop')">
                    <Trash2
                        class="ctx-ic"
                        width="14"
                        height="14" />
                    <span class="ctx-text">Delete stash</span>
                </button>
            </div>
        </div>
    </Teleport>
</template>
