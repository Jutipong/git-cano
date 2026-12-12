<script setup lang="ts">
    import { nextTick, computed, onBeforeUnmount, ref, watch } from 'vue'
    import ILucideArchive from '~icons/lucide/archive'
    import ILucideArrowDown from '~icons/lucide/arrow-down'
    import ILucideLayers from '~icons/lucide/layers'
    import ILucideCloudDownload from '~icons/lucide/cloud-download'
    import ILucideArrowUp from '~icons/lucide/arrow-up'

    import { useRepoStore } from '../stores/repo'
    import { useSyncStore } from '../stores/sync'
    import { useTerminalStore } from '../stores/terminal'
    import { useUiStore } from '../stores/ui'
    import { formatCombo, SYNC_SHORTCUT_ALIASES } from '../utils/shortcuts'
    import { useTabSlider } from '../utils/tabSlider'
    import CloseXIcon from './CloseXIcon.vue'
    import OpenInButton from './OpenInButton.vue'
    import OpenRepoButton from './OpenRepoButton.vue'
    import RepoTabContextMenu, { type RepoTabMenuState } from './RepoTabContextMenu.vue'
    import RepoTabsMenu, { type RepoTabsMenuState } from './RepoTabsMenu.vue'
    import TerminalCountIcon from './TerminalCountIcon.vue'
    import ThinkSpinner from './ThinkSpinner.vue'
    import WorkspaceButton from './WorkspaceButton.vue'

    import type { RepoStatus } from '@shared/types'

    interface Tab {
        path: string
        name: string
    }

    const props = defineProps<{
        tabs: Tab[]
        activeIndex: number
        repo: RepoStatus | null
        refresh: () => Promise<unknown>
    }>()
    const emit = defineEmits<{
        (e: 'select', index: number): void
        (e: 'close', index: number): void
        (e: 'reorder', from: number, to: number): void
        (e: 'create-stash'): void
        (e: 'open-local'): void
        (e: 'clone'): void
        (e: 'kill-terminals', path: string): void
    }>()

    const draggingPath = ref<string | null>(null)
    const activePath = computed(() => props.tabs[props.activeIndex]?.path ?? '')

    function focusTab(index: number) {
        document.querySelectorAll<HTMLElement>('.tab-track .repo-tab')[index]?.focus()
    }

    function onTabKeydown(event: KeyboardEvent, index: number) {
        const count = props.tabs.length
        if (!count) return
        let next = index
        if (event.key === 'ArrowLeft') next = (index - 1 + count) % count
        else if (event.key === 'ArrowRight') next = (index + 1) % count
        else if (event.key === 'Home') next = 0
        else if (event.key === 'End') next = count - 1
        else if (event.key === 'Enter' || event.key === ' ') {
            event.preventDefault()
            emit('select', index)
            return
        } else return
        event.preventDefault()
        emit('select', next)
        void nextTick(() => focusTab(next))
    }

    const ui = useUiStore()

    const syncStore = useSyncStore()
    const repoStore = useRepoStore()
    const terminalStore = useTerminalStore()
    const syncBusy = computed(() => syncStore.busy)

    // Sliding active-tab ring, drawn in the active repo's tab color.
    const tabScroll = ref<HTMLElement | null>(null)
    const { sliderVisible, sliderClass, sliderStyle } = useTabSlider(
        tabScroll,
        '.repo-tab',
        () => `${props.activeIndex}\n${props.tabs.map(tab => tab.path).join('\n')}`,
        () => ui.repoTabColors[activePath.value] ?? 'var(--teal)'
    )

    // Overflow: while the tabs outgrow the strip, ⌄ lists every open repo.
    const hasOverflow = ref(false)

    function measureOverflow() {
        const strip = tabScroll.value
        // 1px of slack: sub-pixel layout (zoom, 125% scaling) can report a strip that fits as one pixel short.
        hasOverflow.value = !!strip && strip.scrollWidth > strip.clientWidth + 1
    }

    // A tab picked from the list, the palette or Ctrl+W's neighbour may sit off screen: bring it into view.
    function revealActiveTab() {
        tabScroll.value?.querySelector('.repo-tab.active')?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
        measureOverflow()
    }

    const overflowObserver = new ResizeObserver(() => measureOverflow())

    // The bar is `v-if="tabs.length"`, so the strip comes and goes with the first / last tab: follow the element.
    watch(
        tabScroll,
        strip => {
            overflowObserver.disconnect()
            if (!strip) return
            overflowObserver.observe(strip)
            // The track grows and shrinks with every added, closed or renamed tab.
            const track = strip.querySelector('.tab-track')
            if (track) overflowObserver.observe(track)
            revealActiveTab()
        },
        { flush: 'post' }
    )
    onBeforeUnmount(() => overflowObserver.disconnect())
    watch(() => `${props.activeIndex}\n${props.tabs.map(tab => tab.path).join('\n')}`, revealActiveTab, { flush: 'post' })

    const tabsMenu = ref<RepoTabsMenuState | null>(null)

    function toggleTabsMenu(event: MouseEvent) {
        if (tabsMenu.value) {
            tabsMenu.value = null
            return
        }
        const rect = (event.currentTarget as HTMLElement).getBoundingClientRect()
        tabsMenu.value = { right: window.innerWidth - rect.right, top: rect.bottom + 4 }
    }

    function actFetch() {
        void syncStore.fetch(repoStore.refreshWithTags)
    }

    function actPull() {
        void syncStore.pull(repoStore.refreshWithTags)
    }

    function actPush() {
        void syncStore.push(props.refresh)
    }

    function onDragStart(tab: Tab, e: DragEvent) {
        draggingPath.value = tab.path
        if (e.dataTransfer) {
            e.dataTransfer.effectAllowed = 'move'
            e.dataTransfer.setData('text/plain', tab.path)
        }
    }

    function onDragOver(index: number, e: DragEvent) {
        e.preventDefault()
        if (e.dataTransfer) e.dataTransfer.dropEffect = 'move'
        const fromPath = draggingPath.value
        if (!fromPath) return
        const from = props.tabs.findIndex(t => t.path === fromPath)
        if (from < 0) return
        const rect = (e.currentTarget as HTMLElement).getBoundingClientRect()
        const side = e.clientX < rect.left + rect.width / 2 ? 'before' : 'after'
        const insertion = side === 'before' ? index : index + 1
        const to = insertion - (from < insertion ? 1 : 0)
        if (to !== from && to >= 0 && to < props.tabs.length) emit('reorder', from, to)
    }

    function onDrop(e: DragEvent) {
        e.preventDefault()
        draggingPath.value = null
    }

    function onDragEnd() {
        draggingPath.value = null
    }

    const tabMenu = ref<RepoTabMenuState | null>(null)

    function openTabMenu(tab: Tab, event: MouseEvent) {
        tabMenu.value = {
            x: event.clientX,
            y: event.clientY,
            path: tab.path,
            name: tab.name,
            color: ui.repoTabColors[tab.path] ?? null,
            terminalCount: terminalStore.terminalCount(tab.path),
        }
    }

    function setTabColor(color: RepoTabMenuState['color']) {
        const path = tabMenu.value?.path
        if (!path) return
        ui.setRepoTabColor(path, color)
    }

    function tabColorHex(path: string) {
        return ui.repoTabColors[path]
    }

    /** Per-repo shell count on the tab's corner badge — live shells count even while their panel is hidden. */
    function terminalTitle(path: string): string {
        const count = terminalStore.terminalCount(path)
        return count === 1 ? '1 terminal running' : `${count} terminals running`
    }
</script>

<template>
    <div
        v-if="tabs.length"
        class="tab-bar">
        <div class="tab-actions">
            <WorkspaceButton show-avatar />
        </div>
        <div class="tab-group">
            <div
                ref="tabScroll"
                class="tab-scroll">
                <span
                    v-show="sliderVisible"
                    class="tab-slider"
                    :class="sliderClass"
                    :style="sliderStyle"
                    aria-hidden="true" />
                <TransitionGroup
                    name="tab"
                    tag="div"
                    class="tab-track"
                    role="tablist"
                    aria-label="Open repositories">
                    <div
                        v-for="(tab, index) in tabs"
                        :key="tab.path"
                        class="repo-tab"
                        :class="{ active: index === activeIndex, dragging: tab.path === draggingPath }"
                        :title="tab.path"
                        role="tab"
                        :aria-selected="index === activeIndex"
                        :tabindex="index === activeIndex ? 0 : -1"
                        draggable="true"
                        @dragstart="onDragStart(tab, $event)"
                        @dragover="onDragOver(index, $event)"
                        @drop="onDrop($event)"
                        @dragend="onDragEnd"
                        @contextmenu.prevent.stop="openTabMenu(tab, $event)"
                        @click="emit('select', index)"
                        @keydown="onTabKeydown($event, index)">
                        <span
                            v-if="ui.repoTabColors[tab.path]"
                            class="repo-tab-color-dot"
                            :style="{ backgroundColor: tabColorHex(tab.path) }"
                            aria-hidden="true" />
                        <span class="repo-tab-name">{{ tab.name }}</span>
                        <TerminalCountIcon
                            v-if="terminalStore.terminalCount(tab.path)"
                            class="repo-tab-terminal"
                            :count="terminalStore.terminalCount(tab.path)"
                            :title="terminalTitle(tab.path)" />
                        <button
                            class="icon-btn danger commit-close-btn tab-close"
                            tabindex="-1"
                            :title="`Close ${tab.name}`"
                            :aria-label="`Close ${tab.name}`"
                            @click.stop="emit('close', index)">
                            <CloseXIcon />
                        </button>
                    </div>
                </TransitionGroup>
            </div>
            <!-- Design 4: "go to" (the repo list) sits with the tabs, before the hairline that opens the actions. -->
            <button
                v-if="hasOverflow || tabsMenu"
                class="tab-overflow-btn"
                :title="`All ${tabs.length} open repositories`"
                aria-label="All open repositories"
                aria-haspopup="listbox"
                :aria-expanded="!!tabsMenu"
                @click="toggleTabsMenu">
                <i-lucide-layers
                    width="14"
                    height="14" />
                <span
                    class="tab-overflow-badge"
                    aria-hidden="true"
                    >{{ tabs.length }}</span
                >
            </button>
            <!-- Outside .tab-scroll so a long tab strip scrolls underneath instead of pushing these off. -->
            <div class="tab-group-actions">
                <OpenRepoButton
                    @open-local="emit('open-local')"
                    @clone="emit('clone')" />
                <OpenInButton :path="activePath" />
            </div>
        </div>
        <RepoTabContextMenu
            :menu="tabMenu"
            @close="tabMenu = null"
            @select-color="setTabColor"
            @kill-terminals="path => emit('kill-terminals', path)" />
        <RepoTabsMenu
            :menu="tabsMenu"
            :tabs="tabs"
            :active-index="activeIndex"
            @select="index => emit('select', index)"
            @close="tabsMenu = null" />
        <!-- Push/Pull pill (design 02: equal segments, each icon in a round tinted chip) + round Fetch and Stash icon buttons (design 04). -->
        <div class="tab-sync-actions">
            <div class="sync-pill">
                <button
                    class="sync-chip primary-action"
                    :class="{ 'has-count': repo?.ahead }"
                    :disabled="!!syncBusy || !repo"
                    :title="`Push (${formatCombo(ui.getShortcut('push'))} / ${formatCombo(SYNC_SHORTCUT_ALIASES.push)})`"
                    aria-label="Push"
                    @click="actPush()">
                    <span
                        class="sync-ic"
                        aria-hidden="true">
                        <ThinkSpinner
                            v-if="syncBusy === 'Push'"
                            compact />
                        <i-lucide-arrow-up
                            v-else
                            width="13"
                            height="13" />
                    </span>
                    <span class="sync-label">Push</span>
                    <span
                        v-if="repo?.ahead"
                        class="sync-count"
                        >{{ repo.ahead }}</span
                    >
                </button>
                <span
                    class="sync-sep"
                    aria-hidden="true" />
                <button
                    class="sync-chip action-pull"
                    :class="{ 'has-count': repo?.behind }"
                    :disabled="!!syncBusy || !repo"
                    :title="`Pull (${formatCombo(ui.getShortcut('pull'))} / ${formatCombo(SYNC_SHORTCUT_ALIASES.pull)})`"
                    aria-label="Pull"
                    @click="actPull()">
                    <span
                        class="sync-ic"
                        aria-hidden="true">
                        <ThinkSpinner
                            v-if="syncBusy === 'Pull'"
                            compact />
                        <i-lucide-arrow-down
                            v-else
                            width="13"
                            height="13" />
                    </span>
                    <span class="sync-label">Pull</span>
                    <span
                        v-if="repo?.behind"
                        class="sync-count"
                        >{{ repo.behind }}</span
                    >
                </button>
            </div>
            <button
                class="sync-icon-btn action-fetch"
                :disabled="!!syncBusy || !repo"
                :title="`Fetch (${formatCombo(ui.getShortcut('fetch'))} / ${formatCombo(SYNC_SHORTCUT_ALIASES.fetch)})`"
                aria-label="Fetch"
                @click="actFetch()">
                <ThinkSpinner
                    v-if="syncBusy === 'Fetch'"
                    compact />
                <i-lucide-cloud-download
                    v-else
                    width="15"
                    height="15" />
            </button>
            <button
                class="sync-icon-btn action-stash"
                :disabled="!repo || !repo.files.length"
                :title="repo?.files.length ? 'Stashes' : 'No changes to stash'"
                aria-label="Stashes"
                @click="emit('create-stash')">
                <i-lucide-archive
                    width="15"
                    height="15" />
            </button>
        </div>
    </div>
</template>
