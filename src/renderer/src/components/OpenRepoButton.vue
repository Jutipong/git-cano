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
                icon: 'folder',
                hint: formatCombo(ui.getShortcut('openRepo')),
                action: () => emit('open-local'),
            },
            {
                label: 'Clone from URL',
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
        <!-- Drawn at the button's full 28px with a padded viewBox (a 16px glyph): a 16px box centred in 28px
             lands on a half device pixel at 125% / 175% scaling and the plus snapped off-centre. -->
        <i-lucide-plus
            width="28"
            height="28"
            viewBox="-9 -9 42 42" />
    </button>
    <ContextMenu
        :menu="openRepoMenu"
        @close="openRepoMenu = null" />
</template>
