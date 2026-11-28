<script setup lang="ts">
    import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
    import CloudUpload from '~icons/lucide/cloud-upload'
    import Copy from '~icons/lucide/copy'
    import Tag from '~icons/lucide/tag'
    import Trash2 from '~icons/lucide/trash2'

    import { useMenuKeyboard } from '../utils/menuKeyboard'
    import MenuHeader from './MenuHeader.vue'
    import ThinkSpinner from './ThinkSpinner.vue'

    export interface TagMenuState {
        x: number
        y: number
        tag: { name: string; hash: string }
        onRemote: boolean
        canPush: boolean
        checkingRemote: boolean
    }

    const props = defineProps<{ menu: TagMenuState | null }>()
    const emit = defineEmits<{
        (e: 'close'): void
        (e: 'copyName', tag: { name: string; hash: string }): void
        (e: 'delete', tag: { name: string; hash: string }): void
        (e: 'push', tag: { name: string; hash: string }): void
        (e: 'deleteRemote', tag: { name: string; hash: string }): void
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

    function act(kind: 'copyName' | 'delete' | 'push' | 'deleteRemote') {
        const tag = props.menu?.tag
        if (!tag) return
        emit('close')
        if (kind === 'copyName') emit('copyName', tag)
        else if (kind === 'delete') emit('delete', tag)
        else if (kind === 'push') emit('push', tag)
        else emit('deleteRemote', tag)
    }

    /** Header subtitle: the tagged commit plus where the tag lives. */
    const tagSummary = computed(() => {
        const menu = props.menu
        if (!menu) return ''
        const where = menu.checkingRemote ? 'checking remote…' : menu.onRemote ? 'on remote' : 'local only'
        return `on ${menu.tag.hash.slice(0, 7)} · ${where}`
    })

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
            class="tag-menu ctx-menu"
            role="menu"
            :style="menuStyle()">
            <MenuHeader
                tone="orange"
                :title="menu.tag.name"
                :subtitle="tagSummary">
                <Tag
                    width="15"
                    height="15" />
            </MenuHeader>
            <button
                v-if="!menu.checkingRemote && !menu.onRemote && menu.canPush"
                class="tag-menu-item ctx-item green"
                @click="act('push')">
                <CloudUpload
                    class="ctx-ic"
                    width="14"
                    height="14" />
                <span class="ctx-text">Push to remote</span>
            </button>
            <button
                class="tag-menu-item ctx-item"
                @click="act('copyName')">
                <Copy
                    class="ctx-ic"
                    width="14"
                    height="14" />
                <span class="ctx-text">Copy tag name</span>
            </button>
            <div class="ctx-danger">
                <div class="ctx-label">Danger</div>
                <button
                    v-if="menu.checkingRemote"
                    class="tag-menu-item ctx-item"
                    disabled>
                    <ThinkSpinner
                        class="ctx-ic"
                        compact />
                    <span class="ctx-text">Checking remote…</span>
                </button>
                <button
                    v-else-if="menu.onRemote"
                    class="tag-menu-item ctx-item danger has-desc"
                    @click="act('deleteRemote')">
                    <Trash2
                        class="ctx-ic"
                        width="14"
                        height="14" />
                    <span class="ctx-text">
                        Delete remote tag
                        <span class="ctx-desc">Removes it from the remote for everyone</span>
                    </span>
                </button>
                <button
                    v-else
                    class="tag-menu-item ctx-item danger"
                    @click="act('delete')">
                    <Trash2
                        class="ctx-ic"
                        width="14"
                        height="14" />
                    <span class="ctx-text">Delete local tag</span>
                </button>
            </div>
        </div>
    </Teleport>
</template>
