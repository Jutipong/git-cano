<script setup lang="ts">
    import { errorMessage } from '@shared/errors'
    import { computed, inject, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
    import ILucideCheck from '~icons/lucide/check'
    import ILucideChevronDown from '~icons/lucide/chevron-down'
    import ILucideChevronRight from '~icons/lucide/chevron-right'
    import ILucideChevronUp from '~icons/lucide/chevron-up'
    import ILucideCircleArrowUp from '~icons/lucide/circle-arrow-up'
    import ILucideCrosshair from '~icons/lucide/crosshair'
    import ILucideGitBranch from '~icons/lucide/git-branch'
    import ILucideGlobe2 from '~icons/lucide/globe2'
    import ILucideRotateCw from '~icons/lucide/rotate-cw'
    import ILucideSearch from '~icons/lucide/search'
    import ILucideSettings2 from '~icons/lucide/settings-2'
    import ILucideTag from '~icons/lucide/tag'
    import ILucideTrash2 from '~icons/lucide/trash2'
    import ILucideZoomIn from '~icons/lucide/zoom-in'

    import canoIcon from '../assets/cano.png'
    import { useRepoStore } from '../stores/repo'
    import { SIDEBAR_SECTION_MIN_HEIGHT, useUiStore, type SidebarSectionKey } from '../stores/ui'
    import { useUiTransientStore, type NotifyOptions, type ToastKind } from '../stores/uiTransient'
    import { useUpdaterStore } from '../stores/updater'
    import { resolveCheckoutMode, stashWasKept, STASH_KEPT_MESSAGE } from '../utils/checkout'
    import { confirmDialog, forcePushConfirm } from '../utils/confirm'
    import { handleListKeydown } from '../utils/listKeyboard'
    import { beginPersistenceBurst, endPersistenceBurst } from '../utils/persistStorage'
    import { promptDialog } from '../utils/prompt'
    import { uniformWindow } from '../utils/virtual'
    import CollapseAllButton from './CollapseAllButton.vue'
    import ContextMenuVue, { type MenuState } from './ContextMenu.vue'
    import LocalBranchContextMenu, { type LocalBranchMenuState } from './LocalBranchContextMenu.vue'
    import StashPanel from './StashPanel.vue'
    import TagContextMenu, { type TagMenuState } from './TagContextMenu.vue'
    import ThinkSpinner from './ThinkSpinner.vue'

    import type { MenuItem, RepoStatus } from '@shared/types'

    const props = defineProps<{ repo: RepoStatus; refresh: () => Promise<unknown> }>()
    const emit = defineEmits<{
        (e: 'interactive-rebase', baseRef: string): void
        (e: 'cherry-pick', hash: string, targetBranch: string): void
        (e: 'merge-branch', source: string, targetBranch: string): void
        (
            e: 'create-tag',
            target: { hash: string | null; subject?: string | null; shortHash?: string | null; branchName?: string | null }
        ): void
    }>()
    const notify = inject<(m: string, t?: ToastKind, o?: NotifyOptions) => void>('notify', () => {})
    const uiTransient = useUiTransientStore()

    const ui = useUiStore()

    const ZOOM_CHOICES = [70, 80, 90, 100, 110, 125, 140, 150]
    const appVersion = ref('')
    const updater = useUpdaterStore()
    const showUpdateButton = computed(
        () => updater.status === 'available' || updater.status === 'downloading' || updater.status === 'downloaded'
    )
    const updateButtonTitle = computed(() => {
        if (updater.status === 'downloaded') return `Restart to install ${updater.downloadedVersion || updater.latestVersion}`
        // macOS / dev cannot auto-update — the click opens the release page, so don't promise a download.
        if (updater.canAuto === false) return `Get update ${updater.latestVersion} — opens the release page`
        return `Download update ${updater.latestVersion}`
    })
    async function handleUpdateButtonClick() {
        if (updater.status === 'downloaded') {
            void updater.installUpdate(notify)
            return
        }
        if (updater.status !== 'available') return
        // macOS (and dev everywhere) has no electron-updater — the dmg is unsigned, so send
        // the user straight to the release page instead of detouring through Settings.
        const auto = await updater.ensureAutoSupport()
        if (auto) void updater.downloadUpdate(notify)
        else void updater.openRelease(notify)
    }
    const zoomMenuOpen = ref(false)
    const zoomMenuRoot = ref<HTMLElement | null>(null)
    function selectZoom(value: number) {
        ui.zoom = value
        zoomMenuOpen.value = false
    }
    function onZoomMenuMouseDown(event: MouseEvent) {
        if (zoomMenuOpen.value && zoomMenuRoot.value && !zoomMenuRoot.value.contains(event.target as Node)) zoomMenuOpen.value = false
    }
    function onZoomMenuKeyDown(event: KeyboardEvent) {
        if (event.key === 'Escape') zoomMenuOpen.value = false
    }
    onMounted(() => {
        void window.api
            .getVersion()
            .then(version => {
                appVersion.value = version
            })
            .catch(() => {})
        void updater.ensureAutoSupport().catch(() => {})
        document.addEventListener('mousedown', onZoomMenuMouseDown)
        document.addEventListener('keydown', onZoomMenuKeyDown)
    })
    onBeforeUnmount(() => {
        document.removeEventListener('mousedown', onZoomMenuMouseDown)
        document.removeEventListener('keydown', onZoomMenuKeyDown)
    })
    const repoStore = useRepoStore()
    const activeDotColor = computed(() => {
        const tab = repoStore.tabs[repoStore.activeTab]
        return tab ? (ui.repoTabColors[tab.path] ?? null) : null
    })
    // Branch/tag data comes from the repo store — refresh() fetches local data alongside the log,
    // while remote tag state is refreshed in the background.
    const local = computed(() => repoStore.branchList?.local ?? [])
    const remote = computed(() => repoStore.branchList?.remote ?? [])
    const tags = computed(() => repoStore.tagList)
    const loadingTags = computed(() => repoStore.loadingTags)
    const loadingRemoteTags = computed(() => repoStore.loadingRemoteTags)
    const localExpanded = computed({
        get: () => ui.sidebarSections.local,
        set: value => {
            ui.sidebarSections.local = value
        },
    })
    const tagsExpanded = computed({
        get: () => ui.sidebarSections.tags,
        set: value => {
            ui.sidebarSections.tags = value
        },
    })
    const allSectionsCollapsed = computed(
        () => !ui.sidebarSections.local && !ui.sidebarSections.remote && !ui.sidebarSections.tags && !ui.sidebarSections.stashes
    )
    function toggleAllSections() {
        const target = allSectionsCollapsed.value
        ui.sidebarSections.local = target
        ui.sidebarSections.remote = target
        ui.sidebarSections.tags = target
        ui.sidebarSections.stashes = target
    }

    // --- Per-card heights ---------------------------------------------------------------------------------------------------------
    // Dragging the gap under a card pins that card for this repo tab; cards without a pinned height keep the automatic flex layout, so
    // a repo that was never resized looks exactly like before. Heights live in the ui store keyed by repo path (persisted).
    /** Rendered heights of the four cards — the ARIA values track what is actually on screen, not just the pinned numbers. */
    const sidebarEl = ref<HTMLElement | null>(null)
    const liveHeights = ref<Partial<Record<SidebarSectionKey, number>>>({})
    const liveMaxHeights = ref<Partial<Record<SidebarSectionKey, number>>>({})
    let sectionObserver: ResizeObserver | null = null
    function measureSections() {
        if (!sidebarEl.value) return
        const next: Partial<Record<SidebarSectionKey, number>> = {}
        for (const el of sidebarEl.value.querySelectorAll<HTMLElement>('[data-sidebar-section]')) {
            const key = el.dataset.sidebarSection as SidebarSectionKey | undefined
            if (key) next[key] = Math.round(el.getBoundingClientRect().height)
        }
        liveHeights.value = next
    }
    const sectionHeights = computed(() => ui.sidebarSectionHeights[props.repo.path] ?? {})
    /** Pinned height of a card, or null when it keeps the automatic layout (also null while collapsed). */
    function sectionHeight(key: SidebarSectionKey): number | null {
        if (!ui.sidebarSections[key]) return null
        const value = sectionHeights.value[key]
        return typeof value === 'number' && Number.isFinite(value) ? Math.max(SIDEBAR_SECTION_MIN_HEIGHT, value) : null
    }
    function sectionStyle(key: SidebarSectionKey) {
        const height = sectionHeight(key)
        return height === null ? undefined : { height: `${height}px`, flex: '0 1 auto' }
    }
    /** The card a handle resizes — the element right above it. */
    function sectionAbove(separator: EventTarget | null): HTMLElement | null {
        const el = separator instanceof HTMLElement ? separator.previousElementSibling : null
        return el instanceof HTMLElement ? el : null
    }
    /** Tallest a card may get while every other open card keeps its 72px floor. */
    function maxSectionHeight(section: HTMLElement): number {
        const parent = section.parentElement
        if (!parent) return SIDEBAR_SECTION_MIN_HEIGHT
        // Leftover space collects above the footer (`margin-top: auto`), and getComputedStyle resolves that
        // `auto` to the used px value — summing margins therefore reserved the free space and capped every
        // drag at roughly the card's current height. Read the gap from the geometry instead.
        const footer = parent.querySelector(':scope > .sidebar-bottom')
        const above = footer?.previousElementSibling
        let free = 0
        if (footer && above) {
            const marginBelowAbove = parseFloat(getComputedStyle(above).marginBottom) || 0
            free = Math.max(0, footer.getBoundingClientRect().top - above.getBoundingClientRect().bottom - marginBelowAbove)
        }
        // Space the other open cards can give up before they hit their own 72px floor.
        let shrinkable = 0
        for (const child of Array.from(parent.children)) {
            if (child === section) continue
            if (!child.classList.contains('sidebar-section') || child.classList.contains('collapsed')) continue
            shrinkable += Math.max(0, child.getBoundingClientRect().height - SIDEBAR_SECTION_MIN_HEIGHT)
        }
        const current = section.getBoundingClientRect().height
        return Math.max(SIDEBAR_SECTION_MIN_HEIGHT, Math.floor(current + free + shrinkable))
    }
    function trackSectionBounds(key: SidebarSectionKey, event: Event) {
        const section = sectionAbove(event.currentTarget)
        if (!section) return
        liveHeights.value = { ...liveHeights.value, [key]: Math.round(section.getBoundingClientRect().height) }
        liveMaxHeights.value = { ...liveMaxHeights.value, [key]: maxSectionHeight(section) }
    }
    function sectionAriaNow(key: SidebarSectionKey): number {
        return liveHeights.value[key] ?? sectionHeight(key) ?? SIDEBAR_SECTION_MIN_HEIGHT
    }
    function sectionAriaMax(key: SidebarSectionKey): number {
        return Math.max(liveMaxHeights.value[key] ?? 0, sectionAriaNow(key))
    }
    function applySectionHeight(key: SidebarSectionKey, height: number, max: number) {
        const value = Math.min(max, Math.max(SIDEBAR_SECTION_MIN_HEIGHT, Math.round(height)))
        liveHeights.value = { ...liveHeights.value, [key]: value }
        ui.setSidebarSectionHeight(props.repo.path, key, value)
    }
    function beginSectionResize(key: SidebarSectionKey, event: MouseEvent) {
        const section = sectionAbove(event.currentTarget)
        if (!section) return
        event.preventDefault()
        // Every mousemove pins a persisted height — stream them into one storage write.
        beginPersistenceBurst()
        const startY = event.clientY
        const startHeight = section.getBoundingClientRect().height
        const max = maxSectionHeight(section)
        liveMaxHeights.value = { ...liveMaxHeights.value, [key]: max }
        // The first move pins the card at its rendered height + the drag delta, so a plain click never freezes the automatic layout.
        const onMove = (moveEvent: MouseEvent) => applySectionHeight(key, startHeight + (moveEvent.clientY - startY), max)
        const onEnd = () => {
            document.body.style.cursor = ''
            document.body.style.userSelect = ''
            window.removeEventListener('mousemove', onMove)
            window.removeEventListener('mouseup', onEnd)
            endPersistenceBurst()
        }
        document.body.style.cursor = 'row-resize'
        document.body.style.userSelect = 'none'
        window.addEventListener('mousemove', onMove)
        window.addEventListener('mouseup', onEnd)
    }
    /** Keyboard twin of the drag handle: arrows step, Shift+Arrow steps faster, Home/End jump to the bounds. */
    function resizeSectionByKey(key: SidebarSectionKey, event: KeyboardEvent) {
        const section = sectionAbove(event.currentTarget)
        if (!section) return
        const step = event.shiftKey ? 40 : 10
        const max = maxSectionHeight(section)
        const current = Math.round(section.getBoundingClientRect().height)
        let next = current
        if (event.key === 'ArrowDown') next = current + step
        else if (event.key === 'ArrowUp') next = current - step
        else if (event.key === 'Home') next = SIDEBAR_SECTION_MIN_HEIGHT
        else if (event.key === 'End') next = max
        else return
        event.preventDefault()
        liveMaxHeights.value = { ...liveMaxHeights.value, [key]: max }
        applySectionHeight(key, next, max)
    }
    function resetSectionHeight(key: SidebarSectionKey) {
        ui.setSidebarSectionHeight(props.repo.path, key, null)
    }
    /** Mini mode: reveal a section (expanding it when collapsed) and bring its card into view. */
    function focusSection(key: SidebarSectionKey) {
        if (!ui.sidebarSections[key]) ui.sidebarSections[key] = true
        void nextTick(() => {
            const section = sidebarEl.value?.querySelector<HTMLElement>(`[data-sidebar-section="${key}"]`)
            section?.scrollIntoView({ block: 'nearest' })
        })
    }
    defineExpose({ focusSection })
    onMounted(() => {
        if (!sidebarEl.value) return
        sectionObserver = new ResizeObserver(measureSections)
        sectionObserver.observe(sidebarEl.value)
        for (const el of sidebarEl.value.querySelectorAll<HTMLElement>('[data-sidebar-section]')) sectionObserver.observe(el)
        measureSections()
    })
    onBeforeUnmount(() => sectionObserver?.disconnect())

    const search = ref('')
    const searchInput = ref<HTMLInputElement | null>(null)
    const searching = computed(() => search.value.trim().length > 0)
    const matchText = (text: string) => text.toLowerCase().includes(search.value.trim().toLowerCase())
    const localFiltered = computed(() => local.value.filter(b => matchText(b.name)))
    const remoteFiltered = computed(() => remote.value.filter(b => matchText(b.name)))
    const tagsFiltered = computed(() => tags.value.filter(t => matchText(t.name)))

    // A repo can carry thousands of tags (git/git: ~1000) or hundreds of remote branches. Rendering them all cost a full-document style
    // recalc on every repo switch, so each list builds only the rows in view (plus overscan), between two spacers that keep the scroll
    // height.
    const LIST_OVERSCAN_ROWS = 8
    const LIST_FALLBACK_ROWS = 60

    /** Window state for one sidebar list. `body` is the list's scrolling `.section-body`, `listStart` the spacer above its first row. */
    function useListWindow(count: () => number) {
        const body = ref<HTMLElement | null>(null)
        const listStart = ref<HTMLElement | null>(null)
        /** Row height plus the gap to the next row, read from the rendered rows (themes size `.branch-row` differently). */
        const rowPitch = ref(32)
        const scroll = ref({ top: 0, height: 0 })
        const range = computed(() =>
            uniformWindow(count(), rowPitch.value, scroll.value.top, scroll.value.height, LIST_OVERSCAN_ROWS, LIST_FALLBACK_ROWS)
        )
        function sync() {
            const bodyEl = body.value
            const startEl = listStart.value
            if (!bodyEl || !startEl) return
            const rows = bodyEl.querySelectorAll<HTMLElement>('.branch-row')
            if (rows.length >= 2) {
                const pitch = rows[1].getBoundingClientRect().top - rows[0].getBoundingClientRect().top
                if (pitch > 0 && Math.abs(pitch - rowPitch.value) > 0.5) rowPitch.value = pitch
            }
            // Loading / empty rows can sit above the list, so measure from the list's own start.
            const listOffset = startEl.getBoundingClientRect().top - bodyEl.getBoundingClientRect().top + bodyEl.scrollTop
            scroll.value = { top: bodyEl.scrollTop - listOffset, height: bodyEl.clientHeight }
        }
        let observer: ResizeObserver | null = null
        onMounted(() => {
            if (!body.value) return
            observer = new ResizeObserver(sync)
            observer.observe(body.value)
        })
        onBeforeUnmount(() => observer?.disconnect())
        /** Home/End must reach the first/last row of the whole list, not the first/last row that happens to be rendered. */
        function onKeydown(event: KeyboardEvent) {
            const bodyEl = body.value
            const target = event.target instanceof HTMLElement ? event.target : null
            const jump = event.key === 'Home' || event.key === 'End'
            if (!bodyEl || !jump || target?.closest('button, input, textarea, select, a')) {
                handleListKeydown(event, '.branch-row')
                return
            }
            event.preventDefault()
            const toEnd = event.key === 'End'
            bodyEl.scrollTop = toEnd ? bodyEl.scrollHeight : 0
            sync()
            void nextTick(() => {
                const rows = bodyEl.querySelectorAll<HTMLElement>('.branch-row')
                const row = toEnd ? rows[rows.length - 1] : rows[0]
                row?.focus()
            })
        }
        return { body, listStart, range, sync, onKeydown }
    }

    const {
        body: localBody,
        listStart: localListStart,
        range: localWindow,
        sync: syncLocalScroll,
        onKeydown: onLocalListKeydown,
    } = useListWindow(() => localFiltered.value.length)
    const visibleLocal = computed(() => localFiltered.value.slice(localWindow.value.start, localWindow.value.end))
    watch([localFiltered, localExpanded, searching], () => syncLocalScroll(), { flush: 'post' })

    const {
        body: remoteBody,
        listStart: remoteListStart,
        range: remoteWindow,
        sync: syncRemoteScroll,
        onKeydown: onRemoteListKeydown,
    } = useListWindow(() => remoteFiltered.value.length)
    const visibleRemote = computed(() => remoteFiltered.value.slice(remoteWindow.value.start, remoteWindow.value.end))

    const {
        body: tagsBody,
        listStart: tagListStart,
        range: tagWindow,
        sync: syncTagScroll,
        onKeydown: onTagListKeydown,
    } = useListWindow(() => tagsFiltered.value.length)
    const visibleTags = computed(() => tagsFiltered.value.slice(tagWindow.value.start, tagWindow.value.end))
    watch([tagsFiltered, tagsExpanded, searching, loadingTags], () => syncTagScroll(), { flush: 'post' })
    const remoteExpanded = computed({
        get: () => ui.sidebarSections.remote,
        set: value => {
            ui.sidebarSections.remote = value
        },
    })
    watch([remoteFiltered, remoteExpanded, searching], () => syncRemoteScroll(), { flush: 'post' })
    const menu = ref<MenuState | null>(null)
    const localBranchMenu = ref<LocalBranchMenuState | null>(null)
    const dropTarget = ref<string | null>(null)
    const activeTag = ref<string | null>(null)
    const tagMenu = ref<TagMenuState | null>(null)
    // A Set, not the store's array: every tag row asks "is this on the remote?", which was O(tags × remote tags) per render.
    const remoteTagNames = computed(() => new Set(repoStore.remoteTagNames))
    const hasRemote = computed(() => repoStore.hasRemote)
    const pendingRemoteTag = ref<string | null>(null)
    const refreshingTags = computed(() => loadingTags.value || loadingRemoteTags.value)
    function refreshTags() {
        if (refreshingTags.value || uiTransient.busy) return
        void repoStore.refreshWithTags()
    }
    /** Deep-link into Settings → Remotes (the same one-shot `toolsTab` flow the command palette uses). */
    function openRemotesSettings() {
        repoStore.toolsTab = 'auth'
        repoStore.toolsOpen = true
    }

    function focusBranch(branch: { name: string; commitHash?: string }) {
        // While soloing, selection is locked to the soloed branch — silently ignore other rows.
        if (repoStore.soloBranch && repoStore.soloBranch !== branch.name) return
        const hash =
            branch.commitHash ??
            repoStore.commits.find(commit =>
                commit.refs.some(ref => ref === branch.name || ref === `HEAD -> ${branch.name}` || ref === `remote:${branch.name}`)
            )?.hash
        if (hash) repoStore.pendingFocusHash = hash
    }

    function toggleSolo(name: string) {
        void repoStore.setSolo(repoStore.soloBranch === name ? null : name)
    }

    async function run(fn: () => Promise<unknown>, ok: string, busyLabel = 'Working…') {
        try {
            let result: unknown = undefined
            await uiTransient.withBusy(async () => {
                result = await fn()
                await props.refresh()
            }, busyLabel)
            if (stashWasKept(result)) notify(STASH_KEPT_MESSAGE, 'warning')
            else notify(ok, 'success')
        } catch (error) {
            notify(errorMessage(error), 'error')
        }
    }

    async function runWithTags(fn: () => Promise<unknown>, ok: string, busyLabel = 'Working…') {
        try {
            await uiTransient.withBusy(async () => {
                await fn()
                await repoStore.refreshWithTags()
            }, busyLabel)
            notify(ok, 'success')
        } catch (error) {
            notify(errorMessage(error), 'error')
        }
    }

    function buildRemoteBranchMenu(branch: { name: string; current: boolean }): MenuItem[] {
        const soloed = repoStore.soloBranch === branch.name
        const items: MenuItem[] = [
            {
                label: `Checkout ${localNameForRemote(branch.name)}`,
                icon: 'git-branch',
                tone: 'green',
                action: () => void checkoutRemote(branch.name),
            },
            {
                label: soloed ? 'Unsolo' : 'Solo',
                accent: true,
                icon: 'crosshair',
                hint: 'view only',
                action: () => toggleSolo(branch.name),
            },
        ]
        // MenuItem has no disabled state — omit delete while soloing (deleteRemoteBranch guards it too)
        if (!repoStore.soloBranch) {
            items.push({
                label: `Delete ${stripRemote(branch.name)}`,
                description: 'Removes the branch from the remote',
                icon: 'trash',
                danger: true,
                section: 'Danger',
                action: () => void deleteRemoteBranch(branch.name),
            })
        }
        return items
    }

    async function checkoutBranch(name: string) {
        if (repoStore.soloBranch && repoStore.soloBranch !== name) return
        const mode = await resolveCheckoutMode(name)
        if (!mode) return
        void run(
            () => window.api.checkout(name, mode),
            `Checked out ${name}`,
            mode === 'stash' ? `Stashing changes and switching to ${name}…` : `Checking out ${name}…`
        )
    }
    function localNameForRemote(name: string) {
        return name.replace(/^(?:remotes\/)?[^/]+\//, '')
    }
    function isRemoteCurrent(name: string) {
        const target = localNameForRemote(name)
        return local.value.some(b => b.name === target && b.current)
    }
    async function checkoutRemote(name: string) {
        if (repoStore.soloBranch && repoStore.soloBranch !== name) return
        if (isRemoteCurrent(name)) {
            notify(`Already on ${localNameForRemote(name)}`, 'error', { asToast: true })
            return
        }
        const target = localNameForRemote(name)
        const mode = await resolveCheckoutMode(target)
        if (!mode) return
        void run(
            () => window.api.checkoutRemote(name, mode),
            `Checked out ${target}`,
            mode === 'stash' ? `Stashing changes and switching to ${target}…` : `Checking out ${target}…`
        )
    }

    async function deleteBranch(name: string) {
        if (repoStore.soloBranch) {
            notify('Unsolo before deleting branches', 'error', { asToast: true })
            return
        }
        const ok = await confirmDialog({
            title: 'Delete branch',
            message: 'The local branch is removed. Commits only on this branch become unreachable.',
            target: { label: 'Branch', rows: [{ icon: 'branch', ref: { name, kind: 'branch' }, meta: 'local' }] },
            note: 'irreversible',
            confirmLabel: 'Delete branch',
            tone: 'danger',
            icon: 'delete',
            confirmIcon: 'delete',
        })
        if (!ok) return
        void run(() => window.api.deleteBranch(name), `Deleted ${name}`)
    }
    async function deleteRemoteBranch(ref: string) {
        if (repoStore.soloBranch) {
            notify('Unsolo before deleting branches', 'error', { asToast: true })
            return
        }
        const label = stripRemote(ref)
        const remoteRef = ref.replace(/^remotes\//, '')
        const ok = await confirmDialog({
            title: 'Delete remote branch',
            message: 'The branch is removed from the remote for everyone. Your local branch is kept.',
            target: {
                label: 'Remote branch',
                rows: [{ icon: 'remote', ref: { name: remoteRef, kind: 'remote' }, meta: remoteRef.split('/')[0] }],
            },
            note: 'irreversible',
            confirmLabel: 'Delete',
            tone: 'danger',
            icon: 'delete',
            confirmIcon: 'delete',
        })
        if (!ok) return
        void run(() => window.api.deleteRemoteBranch(ref), `Remote branch ${label} deleted`)
    }
    async function deleteTag(tag: { name: string; hash: string }) {
        const ok = await confirmDialog({
            title: 'Delete tag',
            message: 'The tag is removed from this repository. A copy already pushed stays on the remote.',
            target: { label: 'Tag', rows: [{ icon: 'tag', ref: { name: tag.name, kind: 'tag' }, meta: 'local' }] },
            note: 'irreversible',
            confirmLabel: 'Delete',
            tone: 'danger',
            icon: 'delete',
            confirmIcon: 'delete',
        })
        if (!ok) return
        void runWithTags(() => window.api.deleteTag(tag.name), `Tag ${tag.name} deleted`)
    }
    function copyTagName(tag: { name: string }) {
        void navigator.clipboard
            .writeText(tag.name)
            .then(() => notify('Tag name copied', 'success'))
            .catch(() => notify('Copy failed', 'error'))
    }
    function pushLocalBranch(branch: LocalBranchMenuState['branch']) {
        void run(() => window.api.pushBranch(branch.name), `Pushed ${branch.name}`)
    }
    function pullLocalBranch(branch: LocalBranchMenuState['branch']) {
        void runWithTags(() => window.api.pullBranch(branch.name), `Pulled ${branch.name}`)
    }
    function pullRebaseCurrentBranch(branch: LocalBranchMenuState['branch']) {
        void runWithTags(() => window.api.pull(true), `Pulled ${branch.name} (rebase)`)
    }
    function rebaseOntoBranch(branch: LocalBranchMenuState['branch']) {
        emit('interactive-rebase', branch.name)
    }
    function mergeIntoCurrentBranch(branch: LocalBranchMenuState['branch']) {
        if (branch.current || branch.detached) return
        if (props.repo.branch === 'HEAD (detached)') return
        emit('merge-branch', branch.name, props.repo.branch)
    }
    function forcePushBranch(branch: LocalBranchMenuState['branch']) {
        void (async () => {
            const ok = await confirmDialog(forcePushConfirm(branch.name))
            if (!ok) return
            void run(() => window.api.pushBranch(branch.name, true), `Force-pushed ${branch.name}`)
        })()
    }
    async function createBranchHere(branch: LocalBranchMenuState['branch']) {
        const result = await promptDialog({
            title: 'Create branch',
            chip: branch.name,
            placeholder: 'Branch name',
            confirmLabel: 'Create',
            existing: local.value.map(b => b.name),
            branchOptions: { checkout: true, localChanges: 'stash' },
        })
        if (!result?.name) return
        void run(
            () => window.api.createBranch(result.name, result.checkout, branch.commitHash ?? undefined, result.localChanges),
            `Created branch ${result.name}`,
            result.localChanges === 'stash' ? `Stashing changes and creating ${result.name}…` : `Creating branch ${result.name}…`
        )
    }
    function createTagHere(branch: LocalBranchMenuState['branch']) {
        const commit = branch.commitHash
            ? (repoStore.commits.find(c => c.hash === branch.commitHash) ?? null)
            : (repoStore.commits.find(c =>
                  c.refs.some(ref => ref === branch.name || ref === `HEAD -> ${branch.name}` || ref === `remote:${branch.name}`)
              ) ?? null)
        const hash = commit?.hash ?? branch.commitHash ?? null
        if (!hash) {
            notify('Cannot locate commit for this branch', 'error')
            return
        }
        emit('create-tag', {
            hash,
            subject: commit?.subject ?? null,
            shortHash: commit?.shortHash ?? hash.slice(0, 7),
            branchName: branch.name,
        })
    }
    function copyBranchName(branch: LocalBranchMenuState['branch']) {
        void navigator.clipboard
            .writeText(branch.name)
            .then(() => notify('Branch name copied', 'success'))
            .catch(() => notify('Copy failed', 'error'))
    }
    function deleteLocalBranch(branch: LocalBranchMenuState['branch']) {
        void deleteBranch(branch.name)
    }
    function pushTagToRemote(tag: { name: string }) {
        void (async () => {
            const ok = await confirmDialog({
                title: 'Push tag',
                message: 'The tag is published to the remote.',
                target: { label: 'Tag', rows: [{ icon: 'tag', ref: { name: tag.name, kind: 'tag' }, meta: 'local → remote' }] },
                confirmLabel: 'Push',
                icon: 'push',
                confirmIcon: 'push',
            })
            if (!ok) return
            pendingRemoteTag.value = tag.name
            void runWithTags(() => window.api.pushTag(tag.name), `Tag ${tag.name} pushed`).finally(() => {
                if (pendingRemoteTag.value === tag.name) pendingRemoteTag.value = null
            })
        })()
    }
    function deleteRemoteTag(tag: { name: string }) {
        void (async () => {
            const ok = await confirmDialog({
                title: 'Delete remote tag',
                message: 'The tag is removed from the remote. The local tag is kept.',
                target: { label: 'Remote tag', rows: [{ icon: 'remote', ref: { name: tag.name, kind: 'tag' }, meta: 'remote' }] },
                note: 'irreversible',
                confirmLabel: 'Delete',
                tone: 'danger',
                icon: 'delete',
                confirmIcon: 'delete',
            })
            if (!ok) return
            pendingRemoteTag.value = tag.name
            void runWithTags(() => window.api.deleteRemoteTag(tag.name), `Remote tag ${tag.name} deleted`).finally(() => {
                if (pendingRemoteTag.value === tag.name) pendingRemoteTag.value = null
            })
        })()
    }
    function openTagMenu(tag: { name: string; hash: string }, event: MouseEvent) {
        tagMenu.value = {
            x: event.clientX,
            y: event.clientY,
            tag,
            onRemote: remoteTagNames.value.has(tag.name),
            canPush: hasRemote.value,
            checkingRemote: loadingRemoteTags.value,
        }
    }
    function focusTag(tag: { name: string; hash: string }) {
        activeTag.value = tag.name
        if (!tag.hash) return
        repoStore.pendingFocusHash = tag.hash
    }
    function openLocalBranchContextMenu(branch: { name: string; current: boolean; commitHash?: string }, event: MouseEvent) {
        localBranchMenu.value = {
            x: event.clientX,
            y: event.clientY,
            branch,
            hasRemote: hasRemote.value,
            currentBranch: props.repo.branch,
            soloed: repoStore.soloBranch === branch.name,
            soloActive: !!repoStore.soloBranch,
        }
    }
    function openRemoteBranchContextMenu(branch: { name: string; current: boolean }, event: MouseEvent) {
        menu.value = {
            x: event.clientX,
            y: event.clientY,
            header: { title: branch.name, subtitle: 'Remote branch', icon: 'globe', tone: 'blue' },
            items: buildRemoteBranchMenu(branch),
        }
    }
    /** Split a drag payload (`kind:value`) on the first colon — branch names may contain slashes but never colons. */
    function parseDropPayload(payload: string): [string, string] | null {
        const at = payload.indexOf(':')
        if (at <= 0) return null
        return [payload.slice(0, at), payload.slice(at + 1)]
    }

    function handleDrop(targetBranch: string, event: DragEvent) {
        event.preventDefault()
        dropTarget.value = null
        if (uiTransient.busy) return
        const payload = event.dataTransfer?.getData('text/plain')
        const parsed = payload ? parseDropPayload(payload) : null
        if (!parsed) return
        const [kind, value] = parsed
        if (kind === 'commit') {
            // Dragging a commit onto a branch cherry-picks it there (hard reset stays in the commit context menu).
            if (!value.trim()) return
            emit('cherry-pick', value.trim(), targetBranch)
        } else if (kind === 'branch' && value !== targetBranch) {
            emit('merge-branch', value, targetBranch)
        }
    }
    function onDragOver(branchName: string, event: DragEvent) {
        if (event.dataTransfer?.types.includes('text/plain')) {
            event.preventDefault()
            event.dataTransfer.dropEffect = 'copy'
            dropTarget.value = branchName
        }
    }
    function stripRemote(name: string) {
        return name.replace(/^(?:remotes\/)?[^/]+\//, '')
    }
</script>

<template>
    <aside
        ref="sidebarEl"
        class="sidebar"
        aria-label="Sidebar">
        <div class="sidebar-toolbar">
            <img
                :src="canoIcon"
                alt="Git Cano"
                title="Git Cano"
                class="sidebar-brand-icon" />
            <div class="section-search">
                <i-lucide-search
                    width="12"
                    height="12" />
                <input
                    ref="searchInput"
                    v-model="search"
                    class="section-search-input"
                    type="text"
                    placeholder="Search…"
                    aria-label="Search sidebar"
                    @keydown.escape.stop="searchInput?.blur()" />
                <button
                    v-if="search"
                    type="button"
                    class="search-clear"
                    aria-label="Clear search"
                    @click="search = ''">
                    ×
                </button>
            </div>
            <CollapseAllButton
                :all-collapsed="allSectionsCollapsed"
                @toggle="toggleAllSections()" />
        </div>

        <div
            class="sidebar-section"
            data-sidebar-section="local"
            :style="sectionStyle('local')"
            :class="{ grow: localExpanded, collapsed: !localExpanded }">
            <div class="section-header">
                <button
                    class="section-toggle"
                    @click="localExpanded = !localExpanded">
                    <i-lucide-chevron-down
                        v-if="localExpanded"
                        width="13"
                        height="13" />
                    <i-lucide-chevron-right
                        v-else
                        width="13"
                        height="13" />
                    <h3>LOCAL BRANCHES <span class="section-count">{{ local.length }}</span></h3>
                </button>
            </div>

            <div
                ref="localBody"
                class="section-body"
                tabindex="0"
                role="listbox"
                aria-label="Local branches"
                @scroll.passive="syncLocalScroll"
                @keydown="onLocalListKeydown">
                <template v-if="localExpanded || searching">
                    <div
                        ref="localListStart"
                        aria-hidden="true"
                        :style="{ height: `${localWindow.padTop}px` }" />
                    <div
                        v-for="branch in visibleLocal"
                        :key="branch.name"
                        class="branch-row"
                        tabindex="-1"
                        role="option"
                        :class="{
                            current: branch.current,
                            'drop-target': dropTarget === branch.name,
                            soloed: repoStore.soloBranch === branch.name,
                            dimmed: !!repoStore.soloBranch && repoStore.soloBranch !== branch.name,
                        }"
                        draggable="true"
                        @click="focusBranch(branch)"
                        @dblclick="!branch.current && checkoutBranch(branch.name)"
                        :title="
                            branch.detached
                                ? 'Detached HEAD — click to locate this commit'
                                : branch.current
                                  ? 'Current branch'
                                  : 'Click to locate · Double-click to checkout'
                        "
                        @contextmenu.prevent="openLocalBranchContextMenu(branch, $event)"
                        @dragstart="$event.dataTransfer?.setData('text/plain', `branch:${branch.name}`)"
                        @dragover="onDragOver(branch.name, $event)"
                        @dragleave="dropTarget = null"
                        @drop="handleDrop(branch.name, $event)">
                        <span
                            v-if="branch.current"
                            class="branch-active-dot"
                            :style="activeDotColor ? { '--dot-color': activeDotColor } : undefined"
                            aria-hidden="true" />
                        <i-lucide-git-branch
                            v-else
                            width="14"
                            height="14" />
                        <span class="branch-name">
                            <template v-if="branch.detached">
                                <span class="branch-detached">HEAD</span>
                                <span class="branch-detached-hash">{{ branch.name }}</span>
                            </template>
                            <template v-else>{{ branch.name }}</template>
                        </span>
                        <span
                            v-if="branch.ahead || branch.behind"
                            class="track-badge">
                            <span
                                v-if="branch.ahead"
                                class="track-ahead"
                                >↑{{ branch.ahead }}</span
                            >
                            <span
                                v-if="branch.behind"
                                class="track-behind"
                                >↓{{ branch.behind }}</span
                            >
                        </span>
                        <button
                            v-if="repoStore.soloBranch === branch.name"
                            class="icon-btn solo-exit"
                            title="Unsolo (show all branches)"
                            @click.stop="repoStore.setSolo(null)">
                            <i-lucide-crosshair
                                width="14"
                                height="14" />
                        </button>
                        <span
                            v-if="!branch.current"
                            class="row-actions">
                            <button
                                v-if="!repoStore.soloBranch"
                                class="icon-btn danger"
                                title="Delete branch"
                                @click.stop="deleteBranch(branch.name)">
                                <i-lucide-trash2
                                    width="14"
                                    height="14" />
                            </button>
                        </span>
                    </div>
                    <div
                        aria-hidden="true"
                        :style="{ height: `${localWindow.padBottom}px` }" />
                </template>
            </div>
        </div>

        <div
            v-if="localExpanded"
            class="sidebar-section-resizer"
            role="separator"
            aria-orientation="horizontal"
            aria-label="Resize local branches section"
            :aria-valuenow="sectionAriaNow('local')"
            :aria-valuemin="SIDEBAR_SECTION_MIN_HEIGHT"
            :aria-valuemax="sectionAriaMax('local')"
            tabindex="0"
            title="Drag to resize · double-click to reset"
            @focus="trackSectionBounds('local', $event)"
            @mousedown="beginSectionResize('local', $event)"
            @dblclick="resetSectionHeight('local')"
            @keydown="resizeSectionByKey('local', $event)" />

        <div
            class="sidebar-section remote-section"
            data-sidebar-section="remote"
            :style="sectionStyle('remote')"
            :class="{ grow: remoteExpanded, collapsed: !remoteExpanded }">
            <div class="section-header">
                <button
                    class="section-toggle"
                    @click="remoteExpanded = !remoteExpanded">
                    <i-lucide-chevron-down
                        v-if="remoteExpanded"
                        width="13"
                        height="13" />
                    <i-lucide-chevron-right
                        v-else
                        width="13"
                        height="13" />
                    <h3>REMOTE BRANCHES <span class="section-count">{{ remote.length }}</span></h3>
                </button>
                <button
                    v-if="!hasRemote"
                    class="icon-btn section-settings-btn"
                    title="Add a remote in Settings → Remotes"
                    aria-label="Open Remotes settings"
                    @click="openRemotesSettings">
                    <i-lucide-settings-2
                        width="14"
                        height="14" />
                </button>
            </div>
            <div
                ref="remoteBody"
                class="section-body"
                tabindex="0"
                role="listbox"
                aria-label="Remote branches"
                @scroll.passive="syncRemoteScroll"
                @keydown="onRemoteListKeydown">
                <template v-if="remoteExpanded || searching">
                    <div
                        v-if="remote.length === 0"
                        class="sidebar-empty">
                        {{ hasRemote ? 'Fetch a remote to see branches' : 'No remote configured' }}
                    </div>
                    <div
                        ref="remoteListStart"
                        aria-hidden="true"
                        :style="{ height: `${remoteWindow.padTop}px` }" />
                    <div
                        v-for="branch in visibleRemote"
                        :key="branch.name"
                        class="branch-row remote"
                        tabindex="-1"
                        role="option"
                        :class="{
                            current: isRemoteCurrent(branch.name),
                            soloed: repoStore.soloBranch === branch.name,
                            dimmed: !!repoStore.soloBranch && repoStore.soloBranch !== branch.name,
                        }"
                        @click="focusBranch(branch)"
                        @dblclick="checkoutRemote(branch.name)"
                        @contextmenu.prevent="openRemoteBranchContextMenu(branch, $event)"
                        :title="
                            isRemoteCurrent(branch.name)
                                ? 'Already checked out locally'
                                : 'Click to locate · Double-click to checkout · Right-click for options'
                        ">
                        <i-lucide-globe2
                            width="14"
                            height="14" />
                        <span class="branch-name">{{ stripRemote(branch.name) }}</span>
                        <button
                            v-if="repoStore.soloBranch === branch.name"
                            class="icon-btn solo-exit"
                            title="Unsolo (show all branches)"
                            @click.stop="repoStore.setSolo(null)">
                            <i-lucide-crosshair
                                width="14"
                                height="14" />
                        </button>
                        <span class="row-actions">
                            <button
                                v-if="!repoStore.soloBranch"
                                class="icon-btn danger"
                                title="Delete remote branch"
                                @click.stop="deleteRemoteBranch(branch.name)">
                                <i-lucide-trash2
                                    width="14"
                                    height="14" />
                            </button>
                        </span>
                    </div>
                    <div
                        aria-hidden="true"
                        :style="{ height: `${remoteWindow.padBottom}px` }" />
                </template>
            </div>
        </div>

        <div
            v-if="remoteExpanded"
            class="sidebar-section-resizer"
            role="separator"
            aria-orientation="horizontal"
            aria-label="Resize remote branches section"
            :aria-valuenow="sectionAriaNow('remote')"
            :aria-valuemin="SIDEBAR_SECTION_MIN_HEIGHT"
            :aria-valuemax="sectionAriaMax('remote')"
            tabindex="0"
            title="Drag to resize · double-click to reset"
            @focus="trackSectionBounds('remote', $event)"
            @mousedown="beginSectionResize('remote', $event)"
            @dblclick="resetSectionHeight('remote')"
            @keydown="resizeSectionByKey('remote', $event)" />

        <div
            class="sidebar-section remote-section"
            data-sidebar-section="tags"
            :style="sectionStyle('tags')"
            :class="{ grow: tagsExpanded, collapsed: !tagsExpanded }">
            <div class="section-header">
                <button
                    class="section-toggle"
                    @click="tagsExpanded = !tagsExpanded">
                    <i-lucide-chevron-down
                        v-if="tagsExpanded"
                        width="13"
                        height="13" />
                    <i-lucide-chevron-right
                        v-else
                        width="13"
                        height="13" />
                    <h3>TAGS <span class="section-count">{{ tags.length }}</span></h3>
                </button>
                <button
                    class="icon-btn section-refresh-btn"
                    title="Refresh tags"
                    aria-label="Refresh tags"
                    :disabled="refreshingTags || !!uiTransient.busy"
                    @click.stop="refreshTags()">
                    <ThinkSpinner
                        v-if="refreshingTags"
                        compact />
                    <i-lucide-rotate-cw
                        v-else
                        width="14"
                        height="14" />
                </button>
            </div>
            <div
                ref="tagsBody"
                class="section-body"
                tabindex="0"
                role="listbox"
                aria-label="Tags"
                @scroll.passive="syncTagScroll"
                @keydown="onTagListKeydown">
                <template v-if="tagsExpanded || searching">
                    <div
                        v-if="loadingTags"
                        class="sidebar-empty">
                        <ThinkSpinner suffix="Loading tags…" />
                    </div>
                    <template v-else>
                        <div
                            v-if="loadingRemoteTags"
                            class="sidebar-empty">
                            <ThinkSpinner suffix="Loading remote tags…" />
                        </div>
                        <div
                            v-if="tags.length === 0 && !loadingRemoteTags"
                            class="sidebar-empty">
                            No tags yet
                        </div>
                        <div
                            ref="tagListStart"
                            aria-hidden="true"
                            :style="{ height: `${tagWindow.padTop}px` }" />
                        <div
                            v-for="tag in visibleTags"
                            :key="tag.name"
                            class="branch-row tag-row"
                            tabindex="-1"
                            role="option"
                            :class="{ active: activeTag === tag.name }"
                            :title="`${tag.name} (${tag.hash ? tag.hash.slice(0, 7) : '?'}) · Click to locate`"
                            @click="focusTag(tag)"
                            @contextmenu.prevent="openTagMenu(tag, $event)">
                            <i-lucide-tag
                                width="13"
                                height="13"
                                :class="{ 'tag-on-remote': remoteTagNames.has(tag.name) }" />
                            <ThinkSpinner
                                v-if="pendingRemoteTag === tag.name"
                                compact
                                class="tag-remote-ic"
                                title="Working…" />
                            <span class="branch-name">{{ tag.name }}</span>
                        </div>
                        <div
                            aria-hidden="true"
                            :style="{ height: `${tagWindow.padBottom}px` }" />
                    </template>
                </template>
            </div>
        </div>

        <div
            v-if="tagsExpanded"
            class="sidebar-section-resizer"
            role="separator"
            aria-orientation="horizontal"
            aria-label="Resize tags section"
            :aria-valuenow="sectionAriaNow('tags')"
            :aria-valuemin="SIDEBAR_SECTION_MIN_HEIGHT"
            :aria-valuemax="sectionAriaMax('tags')"
            tabindex="0"
            title="Drag to resize · double-click to reset"
            @focus="trackSectionBounds('tags', $event)"
            @mousedown="beginSectionResize('tags', $event)"
            @dblclick="resetSectionHeight('tags')"
            @keydown="resizeSectionByKey('tags', $event)" />

        <StashPanel
            :repo-path="repo.path"
            :filter="search"
            :height="sectionHeight('stashes')"
            :refresh="props.refresh" />

        <div
            v-if="ui.sidebarSections.stashes"
            class="sidebar-section-resizer"
            role="separator"
            aria-orientation="horizontal"
            aria-label="Resize stashes section"
            :aria-valuenow="sectionAriaNow('stashes')"
            :aria-valuemin="SIDEBAR_SECTION_MIN_HEIGHT"
            :aria-valuemax="sectionAriaMax('stashes')"
            tabindex="0"
            title="Drag to resize · double-click to reset"
            @focus="trackSectionBounds('stashes', $event)"
            @mousedown="beginSectionResize('stashes', $event)"
            @dblclick="resetSectionHeight('stashes')"
            @keydown="resizeSectionByKey('stashes', $event)" />

        <div class="sidebar-bottom">
            <div class="sidebar-bottom-actions">
                <div
                    ref="zoomMenuRoot"
                    class="zoom-group">
                    <button
                        class="toolbar-icon-button zoom-btn"
                        title="UI zoom"
                        :aria-expanded="zoomMenuOpen"
                        @click="zoomMenuOpen = !zoomMenuOpen">
                        <i-lucide-zoom-in
                            width="15"
                            height="15" />
                        <span class="zoom-label">{{ ui.zoom }}%</span>
                        <i-lucide-chevron-up
                            width="12"
                            height="12" />
                    </button>
                    <div
                        v-if="zoomMenuOpen"
                        class="zoom-menu"
                        role="listbox"
                        aria-label="UI zoom level">
                        <button
                            v-for="value in ZOOM_CHOICES"
                            :key="value"
                            class="zoom-menu-item"
                            :class="{ active: ui.zoom === value }"
                            role="option"
                            :aria-selected="ui.zoom === value"
                            @click="selectZoom(value)">
                            <i-lucide-check
                                v-if="ui.zoom === value"
                                width="13"
                                height="13" />
                            <span
                                v-else
                                class="zoom-menu-bullet" />
                            {{ value }}%
                        </button>
                    </div>
                </div>
                <span
                    v-if="appVersion"
                    class="app-version-divider"
                    aria-hidden="true" />
                <span
                    v-if="appVersion"
                    class="app-version"
                    title="Git Cano version"
                    >Version: {{ appVersion }}</span
                >
                <span
                    v-if="appVersion && showUpdateButton"
                    class="app-version-divider"
                    aria-hidden="true" />
                <button
                    v-if="updater.status === 'available'"
                    class="toolbar-icon-button update-version-btn"
                    :title="updateButtonTitle"
                    @click="handleUpdateButtonClick">
                    <i-lucide-circle-arrow-up
                        width="17"
                        height="17" />
                </button>
                <button
                    v-else-if="updater.status === 'downloading'"
                    class="toolbar-icon-button update-version-btn"
                    :title="`Downloading update… ${updater.progress}%`"
                    @click="handleUpdateButtonClick">
                    <ThinkSpinner compact />
                </button>
                <button
                    v-else-if="updater.status === 'downloaded'"
                    class="toolbar-icon-button update-version-btn"
                    :title="updateButtonTitle"
                    @click="handleUpdateButtonClick">
                    <i-lucide-rotate-cw
                        width="17"
                        height="17" />
                </button>
                <span
                    class="app-version-divider"
                    aria-hidden="true" />
                <button
                    class="toolbar-icon-button"
                    title="Settings"
                    @click="repoStore.toolsOpen = true">
                    <i-lucide-settings-2
                        width="17"
                        height="17" />
                </button>
            </div>
        </div>

        <ContextMenuVue
            :menu="menu"
            @close="menu = null" />
        <LocalBranchContextMenu
            :menu="localBranchMenu"
            @close="localBranchMenu = null"
            @push="pushLocalBranch"
            @pull="pullLocalBranch"
            @pull-rebase="pullRebaseCurrentBranch"
            @force-push="forcePushBranch"
            @rebase-onto="rebaseOntoBranch"
            @merge-into="mergeIntoCurrentBranch"
            @delete="deleteLocalBranch"
            @create-branch-here="createBranchHere"
            @create-tag-here="createTagHere"
            @solo="branch => toggleSolo(branch.name)"
            @copy-name="copyBranchName" />
        <TagContextMenu
            :menu="tagMenu"
            @close="tagMenu = null"
            @copy-name="copyTagName"
            @delete="deleteTag"
            @push="pushTagToRemote"
            @delete-remote="deleteRemoteTag" />
    </aside>
</template>
