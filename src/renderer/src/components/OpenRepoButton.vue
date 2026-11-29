<script setup lang="ts">
    import { ref } from 'vue'
    import ILucidePlus from '~icons/lucide/plus'

    import { useUiStore } from '../stores/ui'
    import { formatCombo } from '../utils/shortcuts'
    import ContextMenu, { type MenuState } from './ContextMenu.vue'

    import type { MenuItem } from '@shared/types'

    const emit = defineEmits<{
        (e: 'open-local'): void
        (e: 'clone'): void
    }>()

    const ui = useUiStore()
    const openRepoMenu = ref<MenuState | null>(null)

    // Same two choices as the empty-state Open repository dialog, with the matching shortcuts shown on the right.
    function buildItems(): MenuItem[] {
        return [
            {
                label: 'Open from local',
                description: 'Pick a folder from your disk',
                icon: 'folder',
                hint: formatCombo(ui.getShortcut('openRepo')),
                action: () => emit('open-local'),
            },
            {
                label: 'Clone from URL',
                description: 'Download a remote repository',
                icon: 'folder-git',
                hint: formatCombo(ui.getShortcut('cloneRepo')),
                action: () => emit('clone'),
            },
        ]
    }

    function toggleOpenRepoMenu(event: MouseEvent) {
        if (openRepoMenu.value) {
            openRepoMenu.value = null
            return
        }
        const btn = event.currentTarget as HTMLElement
        const rect = btn.getBoundingClientRect()
        openRepoMenu.value = { x: rect.left, y: rect.bottom + 4, items: buildItems() }
    }
</script>

<template>
    <button
        class="icon-btn tab-new"
        title="Open from local or clone a repository"
        aria-label="Open or clone a repository"
        aria-haspopup="menu"
        :aria-expanded="!!openRepoMenu"
        @click="toggleOpenRepoMenu">
        <i-lucide-plus
            width="16"
            height="16" />
    </button>
    <ContextMenu
        :menu="openRepoMenu"
        @close="openRepoMenu = null" />
</template>
