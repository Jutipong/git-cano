<script setup lang="ts">
    import { errorMessage } from '@shared/errors'
    import { ref, watch } from 'vue'
    import ILucideSquareArrowOutUpRight from '~icons/lucide/square-arrow-out-up-right'

    import { useUiTransientStore } from '../stores/uiTransient'
    import { fetchOpenInTargets, peekOpenInTargets } from '../utils/openIn'
    import ContextMenu, { type MenuState } from './ContextMenu.vue'

    import type { MenuItem, OpenInTargets } from '@shared/types'

    const props = defineProps<{ path: string }>()

    const openInMenu = ref<MenuState | null>(null)
    const targets = ref<OpenInTargets | null>(null)

    watch(
        () => props.path,
        repoPath => {
            // Shared session cache: the command palette reads the same entry, so neither UI re-scans.
            targets.value = peekOpenInTargets(repoPath)
            void fetchOpenInTargets(repoPath)
                .then(result => {
                    if (props.path === repoPath) targets.value = result
                })
                .catch(() => {})
        },
        { immediate: true }
    )

    function buildItems(): MenuItem[] {
        const run = (fn: () => Promise<unknown>) => {
            fn().catch((error: unknown) => useUiTransientStore().notify(errorMessage(error), 'error'))
        }
        const items: MenuItem[] = [
            {
                label: 'Folder',
                icon: 'folder',
                action: () => run(() => window.api.openInFolder(props.path)),
            },
            {
                label: 'Terminal',
                icon: 'terminal',
                action: () => run(() => window.api.openTerminal(props.path)),
            },
            {
                label: 'VS Code',
                icon: 'vscode',
                action: () => run(() => window.api.openInVSCode(props.path)),
            },
        ]
        // Shown whenever Kiro IDE is installed on the machine
        if (targets.value?.kiro) {
            items.push({
                label: 'Kiro',
                icon: 'kiro',
                action: () => run(() => window.api.openInKiro(props.path)),
            })
        }
        // C#-only entry: shown when the repo has .NET solution/project files and the IDE is installed
        if (targets.value?.visualStudio) {
            items.push({
                label: 'Visual Studio',
                icon: 'visualstudio',
                action: () => run(() => window.api.openInVisualStudio(props.path)),
            })
        }
        // Shown whenever Rider is installed on the machine
        if (targets.value?.rider) {
            items.push({
                label: 'Rider',
                icon: 'rider',
                action: () => run(() => window.api.openInRider(props.path)),
            })
        }
        return items
    }

    function toggleOpenIn(event: MouseEvent) {
        if (openInMenu.value) {
            openInMenu.value = null
            return
        }
        const btn = event.currentTarget as HTMLElement
        const rect = btn.getBoundingClientRect()
        openInMenu.value = { x: rect.left, y: rect.bottom + 4, items: buildItems() }
    }
</script>

<template>
    <button
        class="open-in-btn"
        title="Open in…"
        aria-label="Open active repository in external app"
        aria-haspopup="menu"
        :aria-expanded="!!openInMenu"
        @click="toggleOpenIn">
        <i-lucide-square-arrow-out-up-right
            width="15"
            height="15" />
    </button>
    <ContextMenu
        :menu="openInMenu"
        @close="openInMenu = null" />
</template>
