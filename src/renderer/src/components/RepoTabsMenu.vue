<script setup lang="ts">
    import { computed, nextTick, onBeforeUnmount, onMounted, ref, useTemplateRef, watch } from 'vue'
    import ILucideFolder from '~icons/lucide/folder'
    import ILucideSearch from '~icons/lucide/search'

    import { useTerminalStore } from '../stores/terminal'
    import { useUiStore } from '../stores/ui'
    import { filterPaletteItems } from '../utils/palette'
    import TerminalCountIcon from './TerminalCountIcon.vue'

    /** Where the overflow list opens: its top-right corner, under the `⌄ N` button. */
    export interface RepoTabsMenuState {
        right: number
        top: number
    }

    interface Tab {
        path: string
        name: string
    }

    const props = defineProps<{
        menu: RepoTabsMenuState | null
        tabs: Tab[]
        activeIndex: number
    }>()
    const emit = defineEmits<{
        (e: 'select', index: number): void
        (e: 'close'): void
    }>()

    const ui = useUiStore()
    const terminalStore = useTerminalStore()
    const root = useTemplateRef<HTMLElement>('root')
    const input = useTemplateRef<HTMLInputElement>('input')
    const query = ref('')
    const highlighted = ref(0)

    const rows = computed(() =>
        filterPaletteItems(
            props.tabs.map((tab, index) => ({
                index,
                path: tab.path,
                label: tab.name,
                search: tab.path,
                folder: tab.path.replace(/[\\/][^\\/]*$/, ''),
            })),
            query.value
        )
    )

    // Every open starts clean with the caret in the search field, so typing filters straight away.
    watch(
        () => props.menu,
        menu => {
            if (!menu) return
            query.value = ''
            highlighted.value = 0
            void nextTick(() => input.value?.focus())
        },
        { flush: 'post' }
    )

    watch(query, () => (highlighted.value = 0))

    function pick(index: number) {
        emit('close')
        emit('select', index)
    }

    function moveHighlight(step: number) {
        const count = rows.value.length
        if (!count) return
        highlighted.value = (highlighted.value + step + count) % count
        void nextTick(() => root.value?.querySelector('.repo-tabs-menu-item.highlighted')?.scrollIntoView({ block: 'nearest' }))
    }

    function onInputKeydown(event: KeyboardEvent) {
        if (event.key === 'ArrowDown') moveHighlight(1)
        else if (event.key === 'ArrowUp') moveHighlight(-1)
        else if (event.key === 'Enter') {
            const row = rows.value[highlighted.value]
            if (row) pick(row.index)
        } else if (event.key === 'Escape' || event.key === 'Tab') emit('close')
        else return
        event.preventDefault()
        // The app's global keydown handler must not act on keys the list already used.
        event.stopPropagation()
    }

    function onDocMouseDown(event: MouseEvent) {
        const target = event.target as Element
        // A press on the trigger is left to its own click, which toggles the list closed.
        if (!props.menu || root.value?.contains(target) || target.closest('.tab-overflow-btn')) return
        emit('close')
    }
    onMounted(() => document.addEventListener('mousedown', onDocMouseDown))
    onBeforeUnmount(() => document.removeEventListener('mousedown', onDocMouseDown))
</script>

<template>
    <!-- Teleported like every other menu, so no clipping ancestor cuts it. -->
    <Teleport to="body">
        <div
            v-if="menu"
            ref="root"
            class="repo-tabs-menu ctx-menu"
            :style="{ right: `${menu.right}px`, top: `${menu.top}px` }">
            <label class="repo-tabs-menu-search">
                <i-lucide-search
                    width="14"
                    height="14"
                    aria-hidden="true" />
                <input
                    ref="input"
                    v-model="query"
                    :placeholder="`Search ${tabs.length} open repositories`"
                    aria-label="Search open repositories"
                    spellcheck="false"
                    @keydown="onInputKeydown" />
            </label>
            <div
                class="repo-tabs-menu-list"
                role="listbox"
                aria-label="Open repositories">
                <button
                    v-for="(row, rowIndex) in rows"
                    :key="row.path"
                    class="repo-tabs-menu-item ctx-item"
                    :class="{ highlighted: rowIndex === highlighted }"
                    role="option"
                    :aria-selected="row.index === activeIndex"
                    :title="row.path"
                    tabindex="-1"
                    @mouseenter="highlighted = rowIndex"
                    @click="pick(row.index)">
                    <i-lucide-folder
                        class="ctx-ic"
                        :style="ui.repoTabColors[row.path] ? { '--tone': ui.repoTabColors[row.path] } : undefined"
                        width="14"
                        height="14" />
                    <span class="ctx-text">{{ row.label }}</span>
                    <TerminalCountIcon
                        v-if="terminalStore.terminalCount(row.path)"
                        :count="terminalStore.terminalCount(row.path)" />
                    <span
                        v-if="row.index === activeIndex"
                        class="repo-tabs-menu-current"
                        >current</span
                    >
                    <span
                        v-else
                        class="repo-tabs-menu-folder"
                        >{{ row.folder }}</span
                    >
                </button>
                <span
                    v-if="!rows.length"
                    class="ctx-note"
                    >No open repository matches “{{ query }}”</span
                >
            </div>
        </div>
    </Teleport>
</template>
