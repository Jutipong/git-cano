<script setup lang="ts">
    import { errorMessage } from '@shared/errors'
    import { storeToRefs } from 'pinia'
    import { computed, defineAsyncComponent, nextTick, onBeforeUnmount, onMounted, onUnmounted, provide, ref, watch, type Component } from 'vue'
    import ICatppuccinFolderOpen from '~icons/catppuccin/folder-open'
    import ICodiconCloudDownload from '~icons/codicon/cloud-download'
    import ILucideArchive from '~icons/lucide/archive'
    import ILucideArrowDown from '~icons/lucide/arrow-down'
    import ILucideArrowUp from '~icons/lucide/arrow-up'
    import ILucideCheck from '~icons/lucide/check'
    import ILucideChevronLeft from '~icons/lucide/chevron-left'
    import ILucideCircleX from '~icons/lucide/circle-x'
    import ILucideInfo from '~icons/lucide/info'
    import ILucideRefreshCw from '~icons/lucide/refresh-cw'
    import ILucideTriangleAlert from '~icons/lucide/triangle-alert'
    import ILucideUndo2 from '~icons/lucide/undo-2'
    import ILucideX from '~icons/lucide/x'

    import canoIcon from './assets/cano.png'
    import CloneRepoModal from './components/CloneRepoModal.vue'
    import ConfirmDialog from './components/ConfirmDialog.vue'
    import ErrorDialog from './components/ErrorDialog.vue'
    import FilePanel from './components/FilePanel.vue'
    import GraphView from './components/GraphView.vue'
    import KittScanner from './components/KittScanner.vue'
    import PromptDialog from './components/PromptDialog.vue'
    import ShortcutsModal from './components/ShortcutsModal.vue'
    import Sidebar from './components/Sidebar.vue'
    import SidebarRail from './components/SidebarRail.vue'
    import StashCreateModal from './components/StashCreateModal.vue'
    import SwitchDialog from './components/SwitchDialog.vue'
    import TabBar from './components/TabBar.vue'
    import TagCreateModal from './components/TagCreateModal.vue'
    import TerminalPanel from './components/TerminalPanel.vue'
    import ThinkSpinner from './components/ThinkSpinner.vue'
    import WorkspaceButton from './components/WorkspaceButton.vue'
    import WorkspaceSwitchSplash from './components/WorkspaceSwitchSplash.vue'
    import { useAiStore } from './stores/ai'
    import { useAuthStore } from './stores/auth'
    import type { ConfirmOptions } from './stores/confirm'
    import { useRepoStore } from './stores/repo'
    import { useSyncStore } from './stores/sync'
    import { useTerminalStore } from './stores/terminal'
    import { DEFAULT_TERMINAL_FONT_SIZE, DEFAULT_ZOOM, useUiStore, type SidebarSectionKey } from './stores/ui'
    import { useUiTransientStore, type NotifyOptions, type ToastKind } from './stores/uiTransient'
    import { useUpdaterStore } from './stores/updater'
    import { useWorkspaceStore } from './stores/workspace'
    import { resolveCheckoutMode, stashWasKept, STASH_KEPT_MESSAGE } from './utils/checkout'
    import { confirmDialog } from './utils/confirm'
    import { useMinVisible } from './utils/minVisible'
    import {
        RIGHT_PANEL_MAX_WIDTH,
        RIGHT_PANEL_MIN_WIDTH,
        SIDEBAR_MAX_WIDTH,
        SIDEBAR_MIN_WIDTH,
        computePanelWidths,
    } from './utils/panelLayout'
    import { beginPersistenceBurst, endPersistenceBurst } from './utils/persistStorage'
    import { promptDialog } from './utils/prompt'
    import { eventToCombos, formatCombo, mainKeysOf, SYNC_SHORTCUT_ALIASES } from './utils/shortcuts'
    import { SPLASH_MIN_MS } from './utils/splash'
    import {
        layoutRects,
        nextTerminalTabId,
        paneInDirection,
        paneLayoutIds,
        prevTerminalTabId,
        type PaneDirection,
    } from './utils/terminalTabs'
    import { notifyUndoable } from './utils/undo'

    import type { CommitBranchOption } from './components/CommitContextMenu.vue'
    import type { CommitNode, FileEntry, RepoChangeSource, RepoStatus } from '@shared/types'

    /**
     * Heavy overlays (diff rendering + the syntax tokenizer, markdown, the whole settings modal) are code-split so the boot bundle stays
     * small. They are prefetched while the app is idle, so their first open is instant and behaviour is unchanged.
     */
    const loadDiffView = () => import('./components/DiffView.vue')
    const loadConflictView = () => import('./components/ConflictView.vue')
    const loadFilePreviewModal = () => import('./components/FilePreviewModal.vue')
    const loadToolsModal = () => import('./components/ToolsModal.vue')
    const loadCommandPalette = () => import('./components/CommandPalette.vue')
    const loadBlameModal = () => import('./components/BlameModal.vue')
    const loadFileHistoryModal = () => import('./components/FileHistoryModal.vue')
    const loadReflogModal = () => import('./components/ReflogModal.vue')
    const loadRebaseEditor = () => import('./components/RebaseEditor.vue')
    const loadChangelogModal = () => import('./components/ChangelogModal.vue')
    const loadSquashModal = () => import('./components/SquashModal.vue')
    const DiffView = defineAsyncComponent(loadDiffView)
    const ConflictView = defineAsyncComponent(loadConflictView)
    const FilePreviewModal = defineAsyncComponent(loadFilePreviewModal)
    const ToolsModal = defineAsyncComponent(loadToolsModal)
    const CommandPalette = defineAsyncComponent(loadCommandPalette)
    const BlameModal = defineAsyncComponent(loadBlameModal)
    const FileHistoryModal = defineAsyncComponent(loadFileHistoryModal)
    const ReflogModal = defineAsyncComponent(loadReflogModal)
    const RebaseEditor = defineAsyncComponent(loadRebaseEditor)
    const ChangelogModal = defineAsyncComponent(loadChangelogModal)
    const SquashModal = defineAsyncComponent(loadSquashModal)
    const overlayLoaders = [
        loadDiffView,
        loadConflictView,
        loadFilePreviewModal,
        loadToolsModal,
        loadCommandPalette,
        loadBlameModal,
        loadFileHistoryModal,
        loadReflogModal,
        loadRebaseEditor,
        loadChangelogModal,
        loadSquashModal,
    ]

    const repoStore = useRepoStore()
    const ui = useUiStore()
    const uiTransient = useUiTransientStore()
    const auth = useAuthStore()
    const wsStore = useWorkspaceStore()
    const syncStore = useSyncStore()
    const updater = useUpdaterStore()
    const {
        tabs,
        activeTab,
        commits,
        hasMore,
        selectedFile,
        selectedConflict,
        selectedCommit,
        selectedStash,
        rebaseBase,
        historyFile,
        blameFile,
        previewFile,
        toolsOpen,
        booted,
        switchingWorkspace,
        workspaceSwitch,
    } = storeToRefs(repoStore)
    const repo = computed(() => repoStore.repo)

    const terminalStore = useTerminalStore()
    /**
     * Every repo path that owns at least one shell — each gets its OWN TerminalPanel instance (keyed by path) so its xterm buffers + pty
     * stay alive while another tab is active, while a workspace switch happens, or while the panel is toggled away — hiding only stops
     * painting, and killing is the ✕ buttons' job alone. The list comes from the terminal store itself, NOT from the open repo tabs: a
     * workspace switch empties `tabs`, and panels keyed off it would unmount and throw away the buffers of shells that are still running.
     */
    const terminalPaths = computed(() => Object.keys(terminalStore.terminals))
    /** Panel handles keyed by repo path — a v-for template ref needs the keyed function-ref form. */
    const terminalPanels = ref<
        Record<string, { focusActive: () => void; renameActive: () => void; renameActivePane: () => void } | null>
    >({})
    /** Graph handle — Ctrl+F opens the collapsed commit search and takes the caret. */
    const graphView = ref<{ focusSearch: () => void; revealCommit: (hash: string) => boolean } | null>(null)
    type FullscreenOverlay = { toggleFullscreen: () => void }
    const diffView = ref<FullscreenOverlay | null>(null)
    const conflictView = ref<FullscreenOverlay | null>(null)
    const previewModal = ref<FullscreenOverlay | null>(null)
    // Diff and preview share one fullscreen flag; once both are closed it resets, so the next diff opens windowed as before.
    watch(
        () => !!(selectedFile.value || previewFile.value),
        open => {
            if (!open) uiTransient.overlayFullscreen = false
        }
    )
    /** Path of the repo whose terminal is on screen (the active tab). */
    const activeRepoPath = computed(() => repo?.value?.path ?? null)
    /** True while this repo's panel is the one on screen (active tab, not toggled away). */
    function isTerminalVisible(path: string): boolean {
        return path === activeRepoPath.value && terminalStore.panelVisible(path)
    }
    /** True only for the active repo's terminal while it is expanded. */
    function isExpandedTerminal(path: string): boolean {
        return terminalStore.isExpanded(path) && path === activeRepoPath.value
    }

    /**
     * The repo tab strip's Arrow/Home/End navigation keeps the keyboard on the pills — the carry below is for pointer switches. Set by the
     * capture-phase keydown handler and cleared on the next task, well after the repo-switch watcher has read it.
     */
    let keepKeyboardOnRepoSwitch = false

    /**
     * A repo switch lands the keyboard in the target repo's terminal whenever its panel is already on screen — also when the repo being
     * left had no terminal open (the common git-cano → <repo with a shell> switch). A hidden panel stays hidden, and the tab strip's own
     * arrow navigation leaves focus on the pills instead of pulling it into a shell.
     */
    watch(activeRepoPath, async path => {
        if (!path || keepKeyboardOnRepoSwitch || !terminalStore.panelVisible(path)) return
        await nextTick()
        terminalPanels.value[path]?.focusActive()
    })

    if (ui.rightPanelWidth < RIGHT_PANEL_MIN_WIDTH) ui.rightPanelWidth = RIGHT_PANEL_MIN_WIDTH

    /** Conflicted rows open ConflictView; everything else opens DiffView (mutually exclusive). */
    function selectFilePanel(sel: { path: string; staged: boolean } | null) {
        if (sel && repoStore.conflicts.includes(sel.path)) {
            selectedFile.value = null
            selectedConflict.value = { path: sel.path }
        } else {
            selectedConflict.value = null
            selectedFile.value = sel
        }
    }

    /** Blame's "Show in graph": only commits already loaded in the graph can be revealed (the log is paged). */
    function showBlameCommitInGraph(hash: string) {
        if (graphView.value?.revealCommit(hash)) blameFile.value = null
        else uiTransient.notify('That commit is not loaded in the graph yet — scroll the graph further and try again', 'warning')
    }

    function selectCommit(commit: CommitNode) {
        selectedFile.value = null
        selectedConflict.value = null
        selectedStash.value = null
        selectedCommit.value = commit
    }

    if (ui.sidebarWidth < SIDEBAR_MIN_WIDTH) ui.sidebarWidth = SIDEBAR_MIN_WIDTH

    // --- Mini sidebar -------------------------------------------------------------------------------------------------------------
    // The rail takes the sidebar's place in the layout; the real Sidebar (same component, same state)
    // floats beside it. Hover previews it, clicking a rail icon pins it to that section.
    const sidebarHost = ref<HTMLElement | null>(null)
    const sidebarRef = ref<{ focusSection: (key: SidebarSectionKey) => void } | null>(null)
    const sidebarPeekOpen = ref(false)
    const sidebarPeekPinned = ref(false)
    const sidebarPeekSection = ref<SidebarSectionKey | null>(null)
    let sidebarPeekOpenTimer: ReturnType<typeof setTimeout> | null = null
    let sidebarPeekCloseTimer: ReturnType<typeof setTimeout> | null = null

    function clearSidebarPeekTimers() {
        if (sidebarPeekOpenTimer !== null) clearTimeout(sidebarPeekOpenTimer)
        if (sidebarPeekCloseTimer !== null) clearTimeout(sidebarPeekCloseTimer)
        sidebarPeekOpenTimer = null
        sidebarPeekCloseTimer = null
    }
    function closeSidebarPeek() {
        clearSidebarPeekTimers()
        sidebarPeekOpen.value = false
        sidebarPeekPinned.value = false
        sidebarPeekSection.value = null
    }
    function toggleSidebarMini() {
        ui.sidebarMini = !ui.sidebarMini
        if (!ui.sidebarMini) closeSidebarPeek()
    }
    function openSidebarSection(key: SidebarSectionKey) {
        clearSidebarPeekTimers()
        if (sidebarPeekOpen.value && sidebarPeekPinned.value && sidebarPeekSection.value === key) {
            closeSidebarPeek()
            return
        }
        sidebarPeekOpen.value = true
        sidebarPeekPinned.value = true
        sidebarPeekSection.value = key
        void nextTick(() => sidebarRef.value?.focusSection(key))
    }
    function onSidebarHostEnter() {
        if (!ui.sidebarMini) return
        if (sidebarPeekCloseTimer !== null) clearTimeout(sidebarPeekCloseTimer)
        sidebarPeekCloseTimer = null
        if (sidebarPeekOpen.value || sidebarPeekOpenTimer !== null) return
        sidebarPeekOpenTimer = setTimeout(() => {
            sidebarPeekOpenTimer = null
            sidebarPeekOpen.value = true
        }, 200)
    }
    function onSidebarHostLeave() {
        if (!ui.sidebarMini) return
        if (sidebarPeekOpenTimer !== null) clearTimeout(sidebarPeekOpenTimer)
        sidebarPeekOpenTimer = null
        if (sidebarPeekPinned.value) return
        if (sidebarPeekCloseTimer !== null) clearTimeout(sidebarPeekCloseTimer)
        sidebarPeekCloseTimer = setTimeout(() => {
            sidebarPeekCloseTimer = null
            sidebarPeekOpen.value = false
        }, 220)
    }
    function onSidebarHostEscape(event: KeyboardEvent) {
        if (!sidebarPeekOpen.value) return
        event.stopPropagation()
        closeSidebarPeek()
    }
    function onSidebarOutsidePointer(event: PointerEvent) {
        if (!sidebarPeekOpen.value) return
        if (sidebarHost.value && event.target instanceof Node && sidebarHost.value.contains(event.target)) return
        closeSidebarPeek()
    }
    onMounted(() => document.addEventListener('pointerdown', onSidebarOutsidePointer))
    onBeforeUnmount(() => document.removeEventListener('pointerdown', onSidebarOutsidePointer))
    /**
     * True for the frame in which mini mode flips. The panel itself swaps instantly, so the toggle button must too —
     * its slide/fade is meant for the hover peek, and replaying it on a mode switch made it bounce in (or ghost out over
     * the graph) on its own.
     */
    const sidebarModeSwitching = ref(false)
    // Any path that leaves mini (toolbar, palette, Ctrl+B) must also drop a pinned peek.
    watch(
        () => ui.sidebarMini,
        mini => {
            if (!mini) closeSidebarPeek()
            sidebarModeSwitching.value = true
            requestAnimationFrame(() => requestAnimationFrame(() => (sidebarModeSwitching.value = false)))
        }
    )

    const resizeRef = ref<{ side: 'left' | 'right'; startX: number; startWidth: number } | null>(null)
    /**
     * Tallest the docked strip goes: the full-height overlay's own box — its 60px top edge (48px tab bar + 6px gutter + 6px card offset)
     * down to the app's 6px bottom frame — so the drag reaches the same height as Alt+Enter without switching mode.
     */
    function terminalMaxHeightPx(): number {
        return Math.max(160, window.innerHeight - 66)
    }
    const terminalMaxHeight = ref(terminalMaxHeightPx())

    function updateTerminalMaxHeight() {
        terminalMaxHeight.value = terminalMaxHeightPx()
    }
    /** Layout viewport width in CSS px; window resizes and app zoom both change `innerWidth`. */
    const viewportWidth = ref(window.innerWidth)
    const panelWidths = computed(() => computePanelWidths(viewportWidth.value, ui.sidebarWidth, ui.rightPanelWidth))
    function onWindowResize() {
        updateTerminalMaxHeight()
        // The strip is anchored to the bottom, so a shrunk window would push its top edge past the app frame.
        terminalStore.terminalHeight = Math.min(terminalStore.terminalHeight, terminalMaxHeight.value)
        viewportWidth.value = window.innerWidth
    }
    onMounted(() => window.addEventListener('resize', onWindowResize))
    onUnmounted(() => window.removeEventListener('resize', onWindowResize))
    const tagTarget = ref<{ hash: string | null; subject?: string | null; shortHash?: string | null; branchName?: string | null } | null>(
        null
    )
    const squashTarget = ref<CommitNode | null>(null)
    const stashCreateOpen = ref(false)
    const cloneOpen = ref(false)

    // Splash visibility is stabilized by the shared composable: the boot cover stays for the shared
    // minimum after `booted` flips, and the switch cover for the minimum after `switchingWorkspace`
    // clears — `switchWorkspace` itself no longer waits.
    const bootSplashVisible = useMinVisible(() => !booted.value, { minVisibleMs: SPLASH_MIN_MS })
    const switchSplashVisible = useMinVisible(() => switchingWorkspace.value, { minVisibleMs: SPLASH_MIN_MS })
    const splashVisible = computed(() => bootSplashVisible.value || switchSplashVisible.value)

    // Cached tab switches finish before the delay, so they never flash the "Loading repository…" overlay.
    const loadingRepoVisible = useMinVisible(() => repoStore.loadingRepo, { showDelayMs: 150, minVisibleMs: 400 })
    const showEmptyWorkspace = computed(() => wsStore.names.some(name => name !== wsStore.active))

    provide('notify', (message: string, type?: ToastKind, opts?: NotifyOptions) => uiTransient.notify(message, type, opts))

    // The toast's leading segment: one icon + short label per kind.
    const TOAST_KINDS: Record<ToastKind, { icon: Component; label: string }> = {
        success: { icon: ILucideCheck, label: 'Done' },
        error: { icon: ILucideCircleX, label: 'Error' },
        warning: { icon: ILucideTriangleAlert, label: 'Warning' },
        info: { icon: ILucideInfo, label: 'Info' },
        fetch: { icon: ILucideRefreshCw, label: 'Fetch' },
        pull: { icon: ILucideArrowDown, label: 'Pull' },
        push: { icon: ILucideArrowUp, label: 'Push' },
        stash: { icon: ILucideArchive, label: 'Stash' },
    }

    function openNewRepo() {
        void repoStore.pickAndOpen()
    }

    /**
     * `repoStore.toolsTab` is a one-shot deep-link for the command palette's Settings rows; clearing it on close keeps a plain open (Ctrl+,
     * / the sidebar gear / the palette's plain Settings row) on the first tab (General) instead of the last palette pick.
     */
    function closeTools() {
        toolsOpen.value = false
        repoStore.toolsTab = 'general'
    }

    const autoRefreshTimer = ref<ReturnType<typeof setInterval> | null>(null)
    let refreshTimer: ReturnType<typeof setTimeout> | null = null
    let worktreeRefreshTimer: ReturnType<typeof setTimeout> | null = null

    function startAutoRefresh() {
        if (autoRefreshTimer.value) {
            clearInterval(autoRefreshTimer.value)
            autoRefreshTimer.value = null
        }
        const minutes = ui.refreshInterval
        if (!minutes || minutes <= 0) return
        autoRefreshTimer.value = setInterval(
            () => {
                // Hidden/minimized window: skip — the focus refresh catches up when the user comes back.
                if (repoStore.repo && !document.hidden) void repoStore.refresh()
            },
            minutes * 60 * 1000
        )
    }

    /**
     * Main debounces watcher events by 300ms and this handler by another 400ms, so the echo of our own git action lands ~700ms after that
     * action already refreshed everything. Inside this window, verify with a single status spawn instead of repeating log + branches +
     * remote; a real external change still escalates to a full refresh inside refreshStatusOnly().
     *
     * Worktree events are edits only: they take the cheap status path and never escalate. Ignore them while the window is hidden —
     * the window-focus refresh below catches up when the user comes back.
     */
    const WATCHER_REFRESH_DEDUPE_MS = 1000

    function debouncedRefresh(repoPath: string, source: RepoChangeSource) {
        if (!repoStore.repo || repoStore.repo.path !== repoPath) return
        if (source === 'worktree') {
            if (document.hidden) return
            if (worktreeRefreshTimer) clearTimeout(worktreeRefreshTimer)
            worktreeRefreshTimer = setTimeout(() => {
                worktreeRefreshTimer = null
                void repoStore.refreshWorktreeStatus()
            }, 300)
            return
        }
        if (refreshTimer) clearTimeout(refreshTimer)
        refreshTimer = setTimeout(() => {
            refreshTimer = null
            if (repoStore.refreshAge() < WATCHER_REFRESH_DEDUPE_MS) void repoStore.refreshStatusOnly()
            else void repoStore.refresh()
        }, 400)
    }

    onMounted(() => {
        void repoStore.init()
        void useAiStore().load()
        void auth.load()

        // Warm the code-split overlays during idle time so their first open never shows a load gap.
        const prefetchOverlays = () => {
            for (const load of overlayLoaders) void load()
        }
        if ('requestIdleCallback' in window) window.requestIdleCallback(prefetchOverlays, { timeout: 4000 })
        else setTimeout(prefetchOverlays, 1500)

        const unwatch = window.api.onRepoChanged(debouncedRefresh)
        onUnmounted(unwatch)

        // Window focus fires often (alt-tab) — use the light status-only refresh (1 spawn) and
        // escalate to a full refresh only when something actually changed. Real git activity
        // still arrives via onRepoChanged (debouncedRefresh, full refresh below).
        const onFocus = () => {
            if (repoStore.repo) void repoStore.refreshStatusOnly()
        }
        window.addEventListener('focus', onFocus)
        onUnmounted(() => window.removeEventListener('focus', onFocus))

        startAutoRefresh()
        watch(() => ui.refreshInterval, startAutoRefresh)

        // Silent update check: first run 30s after launch, then every updateCheckHours.
        // 0 = manual only. Only flips the shared updater state — the sidebar button
        // appears solely when a newer release is found.
        let updateTimer: ReturnType<typeof setTimeout> | null = null
        let updateInterval: ReturnType<typeof setInterval> | null = null
        function clearUpdateTimers() {
            if (updateTimer) {
                clearTimeout(updateTimer)
                updateTimer = null
            }
            if (updateInterval) {
                clearInterval(updateInterval)
                updateInterval = null
            }
        }
        function startUpdateSchedule() {
            clearUpdateTimers()
            const hours = ui.updateCheckHours
            if (!hours || hours <= 0) return
            updateTimer = setTimeout(() => {
                updateTimer = null
                void updater.checkForUpdate()
            }, 30 * 1000)
            updateInterval = setInterval(() => void updater.checkForUpdate(), hours * 60 * 60 * 1000)
        }
        startUpdateSchedule()
        watch(() => ui.updateCheckHours, startUpdateSchedule)
        onUnmounted(clearUpdateTimers)

        // First launch after an update: the app version no longer matches the one we saw last time.
        // A blank lastSeenVersion is a fresh install, not an update — never show the changelog then.
        void window.api
            .getVersion()
            .then(current => {
                if (ui.lastSeenVersion && ui.lastSeenVersion !== current) updater.changelogOpen = true
                ui.lastSeenVersion = current
            })
            .catch(() => {})

        // Window menu → What's new
        onUnmounted(window.api.onChangelogOpen(() => (updater.changelogOpen = true)))

        // double-Shift detection for the command palette (two taps within the window)
        const DOUBLE_SHIFT_MS = 400
        let lastShiftTap = 0

        /**
         * App-level shortcuts: open repo, clone, settings, palette, terminal toggle, new terminal tab (Ctrl+T), Ctrl+Tab / Ctrl+Shift+Tab /
         * Alt+←→ while the terminal panel is focused (next / previous entry, wrapping; Ctrl+Tab always takes the key, Alt+←→ only when the entry
         * really changes), Alt+Shift+arrows while it is focused (pane focus inside the active group), Ctrl+W while it is focused (closes the
         * active pane), Alt+Enter (full height while focused; elsewhere
         * toggles fullscreen on the diff / preview / conflict overlay on top), Alt+R (rename the active entry) / Shift+Alt+R (rename the
         * terminal in the active pane) while focused, Alt+F4 while focused (closes the panel through the header ✕'s confirm),
         * commit-search focus and the fixed sync aliases (Ctrl+Shift+F/L/P for fetch/pull/push — captured before xterm, so a focused
         * shell/TUI loses its ^F/^P/^L to them). Returns true when it handled the combo (and preventDefault()s it).
         *
         * This runs twice on purpose. xterm stops propagation of character keys, so a focused shell would otherwise swallow Ctrl+P / Ctrl+,
         * / Ctrl+O entirely — the capture-phase listener below grabs them first and stops the event there, which also keeps the
         * bubble-phase copy from firing a second time. Combos the shell owns (Ctrl+Arrows, Escape, …) are deliberately NOT here: they stay
         * in the bubble handler so TUIs and readline keep receiving them.
         */
        function handleAppShortcut(combos: string[], event: KeyboardEvent): boolean {
            if (!combos.length) return false
            if (combos.includes(ui.getShortcut('openRepo'))) {
                event.preventDefault()
                openNewRepo()
                return true
            }
            if (combos.includes(ui.getShortcut('cloneRepo'))) {
                event.preventDefault()
                cloneOpen.value = true
                return true
            }
            if (combos.includes(ui.getShortcut('settings'))) {
                event.preventDefault()
                repoStore.toolsOpen = true
                return true
            }
            // Command palette (double-Shift is handled above, in the bubble handler)
            if (combos.includes(ui.getShortcut('commandPalette'))) {
                event.preventDefault()
                repoStore.commandPaletteOpen = !repoStore.commandPaletteOpen
                return true
            }
            // Terminal panel: spawn the first shell of the active repo, then show/hide — except that a panel already on screen takes the
            // keyboard back when it sits outside the shell (one press, never a hide). Never kills: killing every shell is palette-only
            // (confirm-guarded), so it has no shortcut.
            if (combos.includes(ui.getShortcut('terminal')) && repoStore.repo) {
                event.preventDefault()
                void toggleTerminal(true)
                return true
            }
            // Mini sidebar (fixed). Ctrl+B stays with the shell while the terminal panel has focus — it is
            // readline's backward-char and tmux's prefix, so the app only takes it outside the panel.
            if (combos.includes('Ctrl+B') && repoStore.repo && !isTerminalPanelFocused()) {
                event.preventDefault()
                toggleSidebarMini()
                return true
            }
            // Ctrl+T opens a shell for the active repo (fixed, captured before xterm so no shell/TUI ever
            // sees it). A missing slot and the per-repo cap are silent no-ops.
            if (combos.includes('Ctrl+T') && repoStore.repo) {
                event.preventDefault()
                void newTerminalTab()
                return true
            }
            // Ctrl+Tab / Ctrl+Shift+Tab cycle the tabs of the repo on screen, but only while the keyboard is inside the terminal panel
            // (like Ctrl+W / Alt+Enter) — the capture twin reaches it before xterm sees the key, and wrapping keeps every tab one press
            // away. Fewer than two entries is a silent no-op that still takes the key.
            const nextTab = combos.includes('Ctrl+Tab')
            const prevTab = combos.includes('Ctrl+Shift+Tab')
            if ((nextTab || prevTab) && isTerminalPanelFocused()) {
                event.preventDefault()
                cycleTerminalTab(prevTab ? -1 : 1)
                return true
            }
            // Alt+←/→ are the arrow twins of Ctrl+Tab / Ctrl+Shift+Tab, but only take a press that actually changes the entry: with a
            // single entry they fall through to the shell so readline/TUIs keep their Alt+Arrow word motion.
            const nextEntry = combos.includes('Alt+ArrowRight')
            const prevEntry = combos.includes('Alt+ArrowLeft')
            if ((nextEntry || prevEntry) && isTerminalPanelFocused() && cycleTerminalTab(prevEntry ? -1 : 1)) {
                event.preventDefault()
                return true
            }
            // Alt+Shift+arrows move between the panes of the split on screen; with no pane in that direction (or no split at all) the
            // press is left to the shell, so readline/TUIs keep their own Alt+Shift+Arrow gestures. Alt+Shift canonicalizes to
            // Shift+Alt (eventToCombos orders Ctrl, Shift, Alt).
            const paneDirection = altPaneDirection(combos)
            if (paneDirection && isTerminalPanelFocused() && moveTerminalPane(paneDirection)) {
                event.preventDefault()
                return true
            }
            // Ctrl+W with the keyboard in the terminal panel targets the shell's tab, not the repo
            // tab: xterm stops character keys, so this has to run in the capture-phase twin. Every
            // other case stays with the fixed Ctrl+W block in the bubble handler (see onKeyDown).
            if (combos.includes('Ctrl+W') && isTerminalPanelFocused()) {
                event.preventDefault()
                void closeActiveTerminalTabByKeyboard()
                return true
            }
            // Alt+Enter is the keyboard twin of the header's maximize button — the terminal-native
            // fullscreen gesture. Scoped to the focused panel like Ctrl+W, so the graph, inputs and
            // every other Alt+Enter habit keep the key.
            if (combos.includes('Alt+Enter') && isTerminalPanelFocused()) {
                event.preventDefault()
                const path = activeRepoPath.value
                if (path) toggleTerminalExpand(path)
                return true
            }
            // Outside the terminal, Alt+Enter is the fullscreen toggle of the overlay on top (preview > diff / conflict).
            // History/Blame cover the diff without a binding, so the key stays inert there instead of toggling the card underneath.
            const overlay = topFullscreenOverlay()
            if (combos.includes('Alt+Enter') && overlay) {
                event.preventDefault()
                overlay.toggleFullscreen()
                return true
            }
            // Shift+Alt+R renames the terminal in the active split pane; check it before Alt+R because the
            // shared letter means the combos are distinct but the split-pane variant is the more specific one.
            if (combos.includes('Shift+Alt+R') && isTerminalPanelFocused()) {
                event.preventDefault()
                const path = activeRepoPath.value
                if (path) terminalPanels.value[path]?.renameActivePane()
                return true
            }
            // Alt+R is the keyboard twin of double-clicking the active entry pill: inline rename, Enter/Esc hand the
            // keyboard back to the shell. Scoped to the focused panel; everywhere else the key is untouched.
            if (combos.includes('Alt+R') && isTerminalPanelFocused()) {
                event.preventDefault()
                const path = activeRepoPath.value
                if (path) terminalPanels.value[path]?.renameActive()
                return true
            }
            // Alt+F4 with the keyboard in the panel is the keyboard twin of the header's ✕: the confirm
            // takes every shell of this repo down instead of the window. xterm would otherwise map F4 to
            // ESC[1;3S and swallow it — the capture twin reaches it first. Outside the panel the combo is
            // left untouched, so the OS keeps its close-window gesture.
            if (combos.includes('Alt+F4') && isTerminalPanelFocused()) {
                event.preventDefault()
                const path = activeRepoPath.value
                if (path) void confirmCloseTerminal(path)
                return true
            }
            // Focus commit-history search (a diff overlay owns Ctrl+F while open, so leave it alone)
            if (combos.includes(ui.getShortcut('searchCommits')) && !selectedFile.value && !selectedConflict.value) {
                event.preventDefault()
                graphView.value?.focusSearch()
                return true
            }
            // Fixed secondary sync aliases (Ctrl+Shift+F/L/P). Placed after the customizable checks above so a pre-existing custom
            // binding on one of these combos keeps winning; the capture-phase twin also reaches them from a focused shell.
            if (!repoStore.commandPaletteOpen && repoStore.repo) {
                if (combos.includes(SYNC_SHORTCUT_ALIASES.fetch)) {
                    event.preventDefault()
                    void syncStore.fetch(repoStore.refreshWithTags)
                    return true
                }
                if (combos.includes(SYNC_SHORTCUT_ALIASES.pull)) {
                    event.preventDefault()
                    void syncStore.pull(repoStore.refreshWithTags)
                    return true
                }
                if (combos.includes(SYNC_SHORTCUT_ALIASES.push)) {
                    event.preventDefault()
                    void syncStore.push(repoStore.refresh)
                    return true
                }
            }
            return false
        }

        /**
         * The same shortcuts one phase earlier, so they also reach the app while a shell has focus. Stopping propagation keeps the
         * bubble-phase handler from handling them a second time and stops the shell from seeing a key the user bound to the app.
         *
         * Alt is routed too because Alt+Enter (terminal full height), Alt+R (rename tab) and Alt+F4 (close panel) are Alt-only — only exact app combos act
         * inside, so every other Alt key still reaches the shell untouched.
         */
        const onKeyDownCapture = (event: KeyboardEvent) => {
            // A non-Shift key breaks a pending double-Shift tap. This has to run here: xterm cancels
            // (preventDefault + stopPropagation) character keys, so the bubble handler never sees the
            // letters typed in the shell, and fast capitals would leave the tap armed for the palette.
            if (event.key !== 'Shift') lastShiftTap = 0
            // The repo tab strip's own arrow navigation keeps focus on the pills — do not let the terminal-focus carry
            // pull it into a shell on the way. Cleared on the next task; the switch's watcher flushes before that.
            if (
                (event.key === 'ArrowLeft' || event.key === 'ArrowRight' || event.key === 'Home' || event.key === 'End') &&
                event.target instanceof Element &&
                event.target.closest('.repo-tab')
            ) {
                keepKeyboardOnRepoSwitch = true
                setTimeout(() => (keepKeyboardOnRepoSwitch = false), 0)
            }
            // Ctrl/Cmd + / − / 0 with the keyboard in the terminal panel resize / reset only the terminal text (the header's
            // A+ / A−), not the app zoom. Kept above the busy gate like app zoom, and stopped here so the bubble zoom never sees it.
            if ((event.metaKey || event.ctrlKey) && isTerminalPanelFocused()) {
                const zoomKeys = mainKeysOf(event)
                const grow = zoomKeys.includes('=') || zoomKeys.includes('+')
                if (grow || zoomKeys.includes('-')) {
                    event.preventDefault()
                    event.stopPropagation()
                    ui.stepTerminalFontSize(grow ? 1 : -1)
                    return
                }
                if (zoomKeys.includes('0')) {
                    event.preventDefault()
                    event.stopPropagation()
                    ui.terminalFontSize = DEFAULT_TERMINAL_FONT_SIZE
                    return
                }
            }
            if (uiTransient.busy) return
            if (event.metaKey || event.ctrlKey || event.altKey) {
                if (handleAppShortcut(eventToCombos(event), event)) event.stopPropagation()
            }
        }

        const onKeyDown = (event: KeyboardEvent) => {
            // app zoom shortcuts — kept above the busy gate so zooming always works
            if (event.metaKey || event.ctrlKey) {
                const zoomKeys = mainKeysOf(event)
                if (zoomKeys.includes('=') || zoomKeys.includes('+')) {
                    event.preventDefault()
                    ui.stepZoom(1)
                    return
                }
                if (zoomKeys.includes('-')) {
                    event.preventDefault()
                    ui.stepZoom(-1)
                    return
                }
                if (zoomKeys.includes('0')) {
                    event.preventDefault()
                    ui.zoom = DEFAULT_ZOOM
                    return
                }
                // Close active repo tab — fixed, works everywhere (even while typing).
                if (eventToCombos(event).includes('Ctrl+W')) {
                    event.preventDefault()
                    if (tabs.value.length > 0) void repoStore.closeTab(activeTab.value)
                    return
                }
            }
            if (uiTransient.busy) return
            if (event.key === 'Escape') {
                if (historyFile.value || blameFile.value || previewFile.value) return
                if (selectedConflict.value) selectedConflict.value = null
                else if (selectedFile.value) selectedFile.value = null
                else if (selectedCommit.value) selectedCommit.value = null
                else if (selectedStash.value) selectedStash.value = null
                return
            }
            // double-Shift opens the command palette — ignored while typing in text fields,
            // otherwise capital letters would fire it
            if (event.key === 'Shift' && !event.repeat && !event.ctrlKey && !event.metaKey && !event.altKey) {
                const target = event.target as HTMLElement | null
                const editable = target?.closest('input, textarea, [contenteditable="true"]')
                // xterm's hidden helper textarea is a <textarea>, but the shell isn't a DOM text
                // field — the palette opens from a focused shell too (Ctrl+P already does via the
                // capture twin). A terminal tab's rename input stays blocked like any other field.
                const inTerminalShell = !!target?.closest('.terminal-panel .xterm')
                if (!editable || inTerminalShell) {
                    const now = Date.now()
                    if (now - lastShiftTap < DOUBLE_SHIFT_MS) {
                        lastShiftTap = 0
                        event.preventDefault()
                        repoStore.commandPaletteOpen = !repoStore.commandPaletteOpen
                        return
                    }
                    lastShiftTap = now
                }
            }
            if (!(event.metaKey || event.ctrlKey)) {
                // '?' opens the shortcuts help modal (only outside text inputs)
                if (event.key === '?' && !event.altKey) {
                    const target = event.target as HTMLElement | null
                    if (target?.closest('input, textarea, [contenteditable="true"]')) return
                    event.preventDefault()
                    repoStore.shortcutsOpen = true
                }
                return
            }

            // Customizable shortcuts (Settings → Shortcuts) — canonical combos, so Ctrl and Cmd both work.
            const combos = eventToCombos(event)

            // App shortcuts (the capture-phase twin of this handler sees them first — see onKeyDownCapture).
            if (handleAppShortcut(combos, event)) return
            // Push/Pull/Fetch.
            // Skipped while typing (Ctrl+Arrows = word jump), palette open (owns Arrows), or no repo.
            if (!repoStore.commandPaletteOpen && repoStore.repo) {
                const target = event.target as HTMLElement | null
                if (!target?.closest('input, textarea, [contenteditable="true"]')) {
                    if (combos.includes(ui.getShortcut('fetch'))) {
                        event.preventDefault()
                        void syncStore.fetch(repoStore.refreshWithTags)
                        return
                    }
                    if (combos.includes(ui.getShortcut('push'))) {
                        event.preventDefault()
                        void syncStore.push(repoStore.refresh)
                        return
                    }
                    if (combos.includes(ui.getShortcut('pull'))) {
                        event.preventDefault()
                        void syncStore.pull(repoStore.refreshWithTags)
                        return
                    }
                }
            }
        }

        onBeforeUnmount(() => {
            if (autoRefreshTimer.value) clearInterval(autoRefreshTimer.value)
            window.removeEventListener('keydown', onKeyDownCapture, true)
            window.removeEventListener('keydown', onKeyDown)
        })
        window.addEventListener('keydown', onKeyDownCapture, true)
        window.addEventListener('keydown', onKeyDown)

        // Ctrl/Cmd+wheel zooms the app itself (steps of ui.zoom) instead of letting
        // Chromium page-zoom behind the app's own zoom setting
        let wheelAcc = 0
        const onWheelZoom = (event: WheelEvent) => {
            if (!(event.ctrlKey || event.metaKey)) return
            event.preventDefault()
            wheelAcc += event.deltaY
            if (Math.abs(wheelAcc) >= 100) {
                ui.stepZoom(wheelAcc < 0 ? 1 : -1)
                wheelAcc = 0
            }
        }
        window.addEventListener('wheel', onWheelZoom, { passive: false })
        onUnmounted(() => window.removeEventListener('wheel', onWheelZoom))
    })

    function beginResize(side: 'left' | 'right', event: MouseEvent) {
        event.preventDefault()
        // The drag mutates a persisted width on every mousemove — collapse them into one storage write.
        beginPersistenceBurst()
        resizeRef.value = {
            side,
            startX: event.clientX,
            startWidth: side === 'left' ? panelWidths.value.sidebar : panelWidths.value.right,
        }
        const onMove = (moveEvent: MouseEvent) => {
            const resize = resizeRef.value
            if (!resize) return
            const delta = moveEvent.clientX - resize.startX
            if (resize.side === 'left')
                ui.sidebarWidth = Math.min(SIDEBAR_MAX_WIDTH, Math.max(SIDEBAR_MIN_WIDTH, resize.startWidth + delta))
            else ui.rightPanelWidth = Math.min(RIGHT_PANEL_MAX_WIDTH, Math.max(RIGHT_PANEL_MIN_WIDTH, resize.startWidth - delta))
        }
        const onEnd = () => {
            resizeRef.value = null
            document.body.style.cursor = ''
            document.body.style.userSelect = ''
            window.removeEventListener('mousemove', onMove)
            window.removeEventListener('mouseup', onEnd)
            endPersistenceBurst()
        }
        document.body.style.cursor = 'col-resize'
        document.body.style.userSelect = 'none'
        window.addEventListener('mousemove', onMove)
        window.addEventListener('mouseup', onEnd)
    }
    /** Vertical drag for the bottom terminal panel — pulls the top edge, so delta grows downward. */
    /** Keyboard twin of the panel drag handles: arrows step, Shift+Arrow steps faster, Home/End jump to the bounds. */
    function resizePanelByKey(side: 'left' | 'right', event: KeyboardEvent) {
        const step = event.shiftKey ? 40 : 10
        const min = side === 'left' ? SIDEBAR_MIN_WIDTH : RIGHT_PANEL_MIN_WIDTH
        const max = side === 'left' ? SIDEBAR_MAX_WIDTH : RIGHT_PANEL_MAX_WIDTH
        const current = side === 'left' ? panelWidths.value.sidebar : panelWidths.value.right
        let next = current
        if (event.key === 'ArrowLeft') next = current + (side === 'left' ? -step : step)
        else if (event.key === 'ArrowRight') next = current + (side === 'left' ? step : -step)
        else if (event.key === 'Home') next = min
        else if (event.key === 'End') next = max
        else return
        event.preventDefault()
        next = Math.min(max, Math.max(min, next))
        if (side === 'left') ui.sidebarWidth = next
        else ui.rightPanelWidth = next
    }

    function resizeTerminalByKey(event: KeyboardEvent) {
        const step = event.shiftKey ? 40 : 10
        const current = terminalStore.terminalHeight
        let next = current
        if (event.key === 'ArrowUp') next = current + step
        else if (event.key === 'ArrowDown') next = current - step
        else if (event.key === 'Home') next = 120
        else if (event.key === 'End') next = terminalMaxHeight.value
        else return
        event.preventDefault()
        terminalStore.terminalHeight = Math.min(terminalMaxHeight.value, Math.max(120, next))
    }

    function beginTerminalResize(event: MouseEvent) {
        event.preventDefault()
        const startY = event.clientY
        const startHeight = terminalStore.terminalHeight
        const maxHeight = terminalMaxHeightPx()
        const onMove = (moveEvent: MouseEvent) => {
            const delta = startY - moveEvent.clientY
            terminalStore.terminalHeight = Math.min(maxHeight, Math.max(120, startHeight + delta))
        }
        const onEnd = () => {
            document.body.style.cursor = ''
            document.body.style.userSelect = ''
            document.body.classList.remove('terminal-resizing')
            window.removeEventListener('mousemove', onMove)
            window.removeEventListener('mouseup', onEnd)
        }
        document.body.style.cursor = 'row-resize'
        document.body.style.userSelect = 'none'
        // Dragging down crosses the panel — keep the shells out of the drag (see `.terminal-resizing` in modern-ui.css).
        document.body.classList.add('terminal-resizing')
        window.addEventListener('mousemove', onMove)
        window.addEventListener('mouseup', onEnd)
    }

    /** Ask to close every shell of one repo — they all die, so this always confirms. */
    async function confirmCloseTerminal(path: string): Promise<void> {
        const count = terminalStore.terminalCount(path)
        if (!count) return
        const ok = await confirmDialog({
            title: count > 1 ? `Close ${count} terminals` : 'Close terminal',
            message:
                count > 1
                    ? 'Their shell sessions end and their scrollback is cleared.'
                    : 'The shell session ends and its scrollback is cleared.',
            target: {
                label: 'Repository',
                rows: [{ icon: 'folder', path, meta: `${count} shell${count > 1 ? 's' : ''}` }],
            },
            confirmLabel: count > 1 ? `Close ${count} terminals` : 'Close terminal',
            tone: 'danger',
            icon: 'terminal',
        })
        if (ok) await terminalStore.closeRepoTerminals(path)
    }

    /** Ask to close one terminal tab — its shell and scrollback die, so this always confirms. */
    async function confirmCloseTerminalTab(path: string, id: string): Promise<boolean> {
        const label = terminalStore.tabLabel(path, id)
        if (!label) return false
        const ok = await confirmDialog({
            title: `Close ${label}`,
            message: 'The shell session ends and its scrollback is cleared.',
            target: { label: 'Terminal', rows: [{ icon: 'terminal', text: label, meta: path.split(/[\\/]/).pop() }] },
            confirmLabel: 'Close terminal',
            tone: 'danger',
            icon: 'terminal',
        })
        if (ok) terminalStore.closeTerminalTab(path, id)
        await nextTick()
        terminalPanels.value[path]?.focusActive()
        return ok
    }

    /** Ask to close one group tab — every shell in the group dies, so this always confirms. */
    async function confirmCloseTerminalGroup(path: string, groupId: string): Promise<boolean> {
        const state = terminalStore.repoTerminals(path)
        const group = state?.groups.find(item => item.id === groupId)
        if (!state || !group) return false
        const label = terminalStore.entryLabel(path, groupId)
        const ok = await confirmDialog({
            title: `Close ${label}`,
            message: 'Their shell sessions end and their scrollback is cleared.',
            target: {
                label: 'Terminals',
                rows: paneLayoutIds(group.layout).map(id => ({
                    icon: 'terminal',
                    text: terminalStore.tabLabel(path, id),
                    meta: path.split(/[\\/]/).pop(),
                })),
            },
            confirmLabel: 'Close group',
            tone: 'danger',
            icon: 'terminal',
        })
        if (ok) terminalStore.closeTerminalGroup(path, groupId)
        await nextTick()
        terminalPanels.value[path]?.focusActive()
        return ok
    }

    /** Panel `+` / Ctrl+T — spawn another shell for this repo; the per-repo cap is a silent no-op. */
    async function addTerminalTab(path: string) {
        await terminalStore.openTerminalTab(path)
    }

    /** Ctrl+T — new shell for the active repo; the no-terminal case goes through toggleTerminal's gate. */
    async function newTerminalTab() {
        const path = activeRepoPath.value
        if (!path) return
        if (terminalStore.terminalExists(path)) await addTerminalTab(path)
        else await toggleTerminal()
    }

    /**
     * Ctrl+Tab / Ctrl+Shift+Tab / Alt+←→ — activate the next (or previous) entry of the active repo, wrapping around. Called only
     * while the keyboard is inside the terminal panel, so the panel's activeId watcher hands the keyboard to the new entry's pane.
     * Returns false when nothing could move (no repo, fewer than two entries) so Alt+←/→ can leave the key to the shell.
     */
    function cycleTerminalTab(direction: 1 | -1): boolean {
        const path = activeRepoPath.value
        const state = path ? terminalStore.repoTerminals(path) : undefined
        const entries = state ? state.entryOrder.map(id => ({ id })) : []
        const next = state
            ? direction === 1
                ? nextTerminalTabId(entries, state.activeEntryId)
                : prevTerminalTabId(entries, state.activeEntryId)
            : null
        if (!path || !next) return false
        terminalStore.setActiveEntry(path, next)
        return true
    }

    /** Alt+Shift+arrow → the pane direction it stands for (the split's keyboard navigation). */
    function altPaneDirection(combos: string[]): PaneDirection | null {
        if (combos.includes('Shift+Alt+ArrowLeft')) return 'left'
        if (combos.includes('Shift+Alt+ArrowRight')) return 'right'
        if (combos.includes('Shift+Alt+ArrowUp')) return 'up'
        if (combos.includes('Shift+Alt+ArrowDown')) return 'down'
        return null
    }

    /**
     * Alt+Shift+arrow — activate the nearest pane inside the active group in that direction. False when the active entry is a single tab
     * or no pane lies that way, so the key reaches the shell.
     */
    function moveTerminalPane(direction: PaneDirection): boolean {
        const path = activeRepoPath.value
        const state = path ? terminalStore.repoTerminals(path) : undefined
        if (!path || !state) return false
        const group = state.groups.find(item => item.id === state.activeEntryId)
        if (!group) return false
        const target = paneInDirection(layoutRects(group.layout), state.activeId, direction)
        if (!target) return false
        terminalStore.setActiveTerminal(path, target)
        return true
    }

    /** True while the keyboard focus sits inside a terminal panel (hidden panels can't hold focus). */
    /** The Alt+Enter-capable overlay painted on top, in DOM order (the preview mounts after the diff), or null. */
    function topFullscreenOverlay(): FullscreenOverlay | null {
        if (previewFile.value) return previewModal.value
        if (historyFile.value || blameFile.value) return null
        if (selectedFile.value) return diffView.value
        if (selectedConflict.value) return conflictView.value
        return null
    }

    function isTerminalPanelFocused(): boolean {
        const active = document.activeElement
        return active instanceof Element && !!active.closest('.terminal-panel')
    }

    /**
     * True while the keyboard is on the terminal panel's own furniture — its shell, tabs and header buttons plus the docked drag handle
     * (`.terminal-splitter`), which lives in `.app` but belongs to the panel. `Ctrl+`` uses it to tell "the user is already here" (hide)
     * from "the panel is on screen but the keyboard is elsewhere" (focus).
     */
    function terminalOwnsKeyboard(): boolean {
        const active = document.activeElement
        return active instanceof Element && (!!active.closest('.terminal-panel') || !!active.closest('.terminal-splitter'))
    }

    /**
     * Ctrl+W with the keyboard in the terminal panel — closes the shell's tab through the same confirm as its ✕. A cancelled dialog hands
     * focus back to the shell: the dialog moved it to its own button, and leaving it there would make the next Ctrl+W close the repo tab
     * instead.
     */
    async function closeActiveTerminalTabByKeyboard() {
        const path = activeRepoPath.value
        const id = path ? terminalStore.repoTerminals(path)?.activeId : null
        if (!path || !id) return
        await confirmCloseTerminalTab(path, id)
    }

    /**
     * The graph toolbar button / Ctrl+` / palette "Terminal": spawn the first shell when the repo has none, otherwise show or hide the
     * panel. It never kills anything — the ✕ buttons own that. Hiding never resizes either: the full-height state survives, so any gesture
     * that shows the panel again brings the overlay straight back (the header's minimize button is the only way down to the strip). Showing
     * always hands the keyboard back to the active shell; a repo/workspace switch does too whenever the target repo's panel is already on
     * screen (see the activeRepoPath watcher) — a hidden target stays hidden.
     *
     * `focusIfVisible` is the Ctrl+` shortcut's mode: a panel that is already on screen but whose shell lost the keyboard (commit-message
     * textarea, graph, sidebar) takes the keyboard back instead of hiding, so one press always lands in the terminal. The toolbar button
     * and the palette keep the plain toggle — their hint says show/hide.
     */
    async function toggleTerminal(focusIfVisible = false) {
        const path = repoStore.tabs[repoStore.activeTab]?.path
        if (!path) return
        if (terminalStore.terminalExists(path)) {
            if (terminalStore.panelVisible(path)) {
                if (focusIfVisible && !terminalOwnsKeyboard()) {
                    terminalPanels.value[path]?.focusActive()
                    return
                }
                terminalStore.hideTerminals(path)
            } else {
                terminalStore.showTerminals(path)
                // Hidden panels are `display: none`, which blurred the shell's textarea.
                await nextTick()
                terminalPanels.value[path]?.focusActive()
            }
            return
        }
        const available = await window.api.terminalAvailable().catch(() => false)
        if (!available) {
            uiTransient.notify('Terminal is unavailable — the native module could not be loaded', 'error')
            return
        }
        await terminalStore.openTerminalTab(path)
    }

    /**
     * Kill every shell of every repository — the palette command and its shortcut. Confirm first: it ends shells of repos that are not even
     * on screen.
     */
    async function killAllTerminals() {
        const total = Object.values(terminalStore.terminals).reduce((sum, state) => sum + state.tabs.length, 0)
        if (!total) {
            uiTransient.notify('No terminals are running', 'info')
            return
        }
        const runningIn = Object.entries(terminalStore.terminals)
            .filter(([, state]) => state.tabs.length > 0)
            .map(([path, state]) => ({
                icon: 'folder' as const,
                path,
                meta: `${state.tabs.length} shell${state.tabs.length > 1 ? 's' : ''}`,
            }))
        const ok = await confirmDialog({
            title: `Kill ${total} terminal${total > 1 ? 's' : ''}`,
            message: 'Every running shell ends, including those of repositories that are not on screen.',
            target: { label: 'Running in', rows: runningIn },
            confirmLabel: 'Kill all',
            tone: 'danger',
            icon: 'kill',
        })
        if (!ok) return
        const killed = await terminalStore.killAllTerminals()
        uiTransient.notify(`Killed ${killed} terminal${killed === 1 ? '' : 's'}`, 'success')
    }

    /**
     * One shell ended on its own (exit / Ctrl+D / crash) — drop just that tab, exactly like a manual close but without the confirm: the
     * process is already gone, so there is nothing to end. When it was the repo's last terminal the panel unmounts with it.
     */
    function handleTerminalExit(path: string, id: string) {
        terminalStore.closeTerminalTab(path, id)
    }

    /** Expand the terminal over the whole center column (graph hidden) or restore its height. */
    function toggleTerminalExpand(path: string) {
        terminalStore.setExpanded(path, !terminalStore.isExpanded(path))
        // The teleport move detaches the panel (and the click focused the header button), so the
        // keyboard has to come back to the active shell — same promise as showing the panel.
        void nextTick(() => terminalPanels.value[path]?.focusActive())
    }

    async function run(label: string, fn: () => Promise<unknown>, busyLabel = 'Working…') {
        try {
            let result: unknown = undefined
            await uiTransient.withBusy(async () => {
                result = await fn()
                await repoStore.refresh()
            }, busyLabel)
            if (stashWasKept(result)) uiTransient.notify(STASH_KEPT_MESSAGE, 'warning')
            else uiTransient.notify(label, 'success')
        } catch (error) {
            uiTransient.notify(errorMessage(error), 'error')
        }
    }

    function checkoutCommit(commit: CommitNode) {
        void run(`Checked out ${commit.shortHash}`, () => window.api.checkoutCommit(commit.hash), `Checking out ${commit.shortHash}…`)
    }

    /** Checkout from the commit menu's branch list — local branches switch directly, remote refs create/track their local branch. */
    async function checkoutBranchFromMenu(branch: CommitBranchOption) {
        const solo = repoStore.soloBranch
        if (solo && solo !== branch.name && solo !== branch.remoteRef) return
        const mode = await resolveCheckoutMode(branch.name)
        if (!mode) return
        const target = branch.kind === 'remote' ? (branch.remoteRef ?? branch.name) : branch.name
        void run(
            `Checked out ${branch.name}`,
            () => (branch.kind === 'remote' ? window.api.checkoutRemote(target, mode) : window.api.checkout(target, mode)),
            mode === 'stash' ? `Stashing changes and switching to ${branch.name}…` : `Checking out ${branch.name}…`
        )
    }

    async function createBranchAt(commit: CommitNode) {
        // The refresh that painted this graph already loaded the branch list — no extra spawn just to validate the name.
        const cachedBranches = repoStore.branchList?.local
        const existing = cachedBranches
            ? cachedBranches.map(branch => branch.name)
            : await window.api
                  .branches()
                  .then(branches => branches.local.map(branch => branch.name))
                  .catch(() => [] as string[])
        const result = await promptDialog({
            title: 'Create branch',
            chip: commit.shortHash,
            chipDetail: commit.subject,
            placeholder: 'Branch name',
            confirmLabel: 'Create',
            existing,
            branchOptions: { checkout: true, localChanges: 'stash' },
        })
        if (result?.name)
            void run(
                `Created branch ${result.name}`,
                () => window.api.createBranch(result.name, result.checkout, commit.hash, result.localChanges),
                result.localChanges === 'stash'
                    ? `Stashing changes and creating ${result.name}…`
                    : `Creating branch ${result.name}…`
            )
    }

    /** The Changes panel's status letter for a working-tree file (untracked counts as added, rename/copy as modified). */
    function changeBadge(file: FileEntry): string {
        const code = file.staged.trim() || file.unstaged.trim()
        if (code === '?') return 'A'
        if (code === 'R' || code === 'C') return 'M'
        return code || 'M'
    }

    async function showUncommittedChanges(files: FileEntry[]) {
        const manage = await confirmDialog({
            title: 'Uncommitted changes',
            message: 'This action needs a clean working tree.',
            changes: files.map(file => ({ path: file.path, badge: changeBadge(file) })),
            footnote: 'Stash or commit them, then try again',
            confirmLabel: 'Create stash',
        })
        if (manage) stashCreateOpen.value = true
    }

    /** "1 file" / "5 files" — the conflict count in the merge and cherry-pick dialogs. */
    function fileCount(count: number): string {
        return `${count} file${count === 1 ? '' : 's'}`
    }

    async function ensureCleanWorktree(): Promise<RepoStatus | null> {
        let current: RepoStatus
        try {
            current = await window.api.status()
        } catch (error) {
            uiTransient.notify(errorMessage(error), 'error')
            return null
        }
        if (current.files.length > 0) {
            await showUncommittedChanges(current.files)
            return null
        }
        return current
    }

    async function runGitFlow(repoPath: string, busyLabel: string, action: () => Promise<void>, doneMessage: string) {
        try {
            await uiTransient.withBusy(async () => {
                await action()
                await repoStore.refresh()
            }, busyLabel)
            await notifyUndoable(repoPath, doneMessage)
        } catch (error) {
            // A conflict leaves unmerged files behind — refresh anyway so they paint instead of going stale.
            await repoStore.refresh().catch(() => {})
            uiTransient.notify(errorMessage(error), 'error')
        }
    }

    async function cherryPickOnto(hash: string, targetBranch: string) {
        if (uiTransient.busy) return
        const short = hash.slice(0, 7)
        const current = await ensureCleanWorktree()
        if (!current) return

        const currentTarget = current.branch === 'HEAD (detached)' ? 'HEAD' : current.branch
        const switching = targetBranch !== currentTarget
        let status: ConfirmOptions['status']
        let conflicts: string[] = []
        try {
            const check = await uiTransient.withBusy(
                () => window.api.cherryPickCheck(hash, targetBranch),
                `Checking cherry-pick onto ${targetBranch}…`
            )
            conflicts = check.conflicts
            status = !check.supported
                ? { kind: 'unknown', text: 'Conflict check unavailable' }
                : check.fastForward
                  ? { kind: 'warn', text: 'Already in this branch — pick would come out empty' }
                  : conflicts.length
                    ? { kind: 'warn', text: fileCount(conflicts.length) }
                    : { kind: 'ok', text: 'Can be picked without conflicts', detail: `${short} is replayed as a new commit on ${targetBranch}.` }
        } catch {
            status = { kind: 'unknown', text: 'Conflict check unavailable' }
        }
        const willConflict = conflicts.length > 0
        const ok = await confirmDialog({
            title: 'Cherry-pick commit',
            message: switching
                ? willConflict
                    ? `Will checkout "${targetBranch}" to resolve conflicts.`
                    : `Will checkout "${targetBranch}" first, then pick ${short} onto it.`
                : `Pick ${short} onto "${targetBranch}"?`,
            flow: {
                from: short,
                to: targetBranch,
                label: 'cherry-pick',
                toNote: switching ? 'will be checked out' : 'current branch',
            },
            status,
            conflicts,
            footnote: willConflict ? 'Abort anytime from Changes' : 'Undo available after the pick',
            confirmLabel: willConflict ? 'Cherry-pick & resolve' : 'Cherry-pick',
        })
        if (!ok) return
        await runGitFlow(
            current.path,
            `Cherry-picking onto ${targetBranch}…`,
            async () => {
                if (switching) await window.api.checkout(targetBranch, 'keep')
                await window.api.cherryPick(hash)
            },
            `Cherry-picked ${short} onto ${targetBranch}`
        )
    }

    function cherryPickCommit(commit: CommitNode) {
        const current = repoStore.repo?.branch
        if (!current) return
        void cherryPickOnto(commit.hash, current === 'HEAD (detached)' ? 'HEAD' : current)
    }

    async function mergeBranchOnto(source: string, targetBranch: string) {
        if (uiTransient.busy) return
        const current = await ensureCleanWorktree()
        if (!current) return

        let status: ConfirmOptions['status']
        let conflicts: string[] = []
        let fastForward = false
        let commits: number | undefined
        try {
            const check = await uiTransient.withBusy(
                () => window.api.mergeCheckConflicts(source, targetBranch),
                `Checking merge of ${source} into ${targetBranch}…`
            )
            conflicts = check.conflicts
            fastForward = check.fastForward
            commits = check.commits
            status = !check.supported
                ? { kind: 'unknown', text: 'Conflict check unavailable (git too old)' }
                : conflicts.length
                  ? { kind: 'warn', text: fileCount(conflicts.length) }
                  : fastForward
                    ? {
                          kind: 'ok',
                          text: 'Fast-forward',
                          detail: `${targetBranch} just moves up to ${source}. No new commit, no conflicts possible.`,
                      }
                    : { kind: 'ok', text: 'Merges cleanly', detail: `A merge commit is created on ${targetBranch}.` }
        } catch {
            status = { kind: 'unknown', text: 'Conflict check unavailable' }
        }
        const willConflict = conflicts.length > 0
        const targetIsCurrent = targetBranch === current.branch
        const ok = await confirmDialog({
            title: 'Merge branch',
            message: willConflict
                ? `Will checkout "${targetBranch}" to resolve conflicts.`
                : 'Merges without switching your current branch.',
            flow: {
                from: source,
                to: targetBranch,
                commits,
                fastForward,
                toNote: targetIsCurrent ? 'current branch' : willConflict ? 'will be checked out' : 'not checked out',
            },
            status,
            conflicts,
            footnote: willConflict ? 'Abort anytime from Changes' : 'Undo available after the merge',
            confirmLabel: willConflict ? 'Merge & resolve' : 'Merge',
        })
        if (!ok) return
        await runGitFlow(
            current.path,
            `Merging ${source} into ${targetBranch}…`,
            async () => {
                await window.api.mergeInto(source, targetBranch)
            },
            `Merged ${source} into ${targetBranch}`
        )
    }

    async function revertCommit(commit: CommitNode) {
        const ok = await confirmDialog({
            title: 'Revert commit',
            message: `A new commit on ${repoStore.repo?.branch ?? 'HEAD'} undoes these changes.`,
            target: { label: 'Commit', rows: [{ icon: 'commit', hash: commit.shortHash, text: commit.subject }] },
            note: 'undoable',
            confirmLabel: 'Revert',
            icon: 'revert',
        })
        if (!ok) return
        try {
            await uiTransient.withBusy(async () => {
                await window.api.revertCommit(commit.hash)
                await repoStore.refresh()
            }, 'Reverting commit…')
            await notifyUndoable(repoStore.repo?.path, `Reverted ${commit.shortHash}`)
        } catch (error) {
            uiTransient.notify(errorMessage(error), 'error')
        }
    }

    async function resetTo(commit: CommitNode, mode: 'soft' | 'hard') {
        const branch = repoStore.repo?.branch ?? 'HEAD'
        const move: ConfirmOptions['target'] = {
            label: 'Move',
            rows: [{ ref: { name: branch, kind: 'branch' }, to: { name: commit.shortHash, kind: 'hash' }, text: commit.subject }],
        }
        const softReset: ConfirmOptions = {
            title: `Soft reset ${branch}`,
            message: 'Moves the branch. Changes from the undone commits stay staged — nothing is lost.',
            target: move,
            note: 'undoable',
            confirmLabel: 'Soft reset',
            icon: 'reset',
            confirmIcon: 'reset',
        }
        const hardReset: ConfirmOptions = {
            title: `Hard reset ${branch}`,
            message: 'Moves the branch and overwrites the index and working tree.',
            target: move,
            effects: [
                { kind: 'lost', text: 'All uncommitted changes are lost' },
                { kind: 'kept', text: `Commits after ${commit.shortHash} stay in the reflog` },
            ],
            note: 'undoable',
            confirmLabel: 'Hard reset',
            tone: 'danger',
            icon: 'reset',
            confirmIcon: 'reset',
        }
        const ok = await confirmDialog(mode === 'soft' ? softReset : hardReset)
        if (!ok) return
        try {
            await uiTransient.withBusy(async () => {
                await window.api.resetTo(commit.hash, mode)
                await repoStore.refresh()
            }, `Resetting to ${commit.shortHash}…`)
            void notifyUndoable(repoStore.repo?.path, `Reset to ${commit.shortHash} (${mode})`)
        } catch (error) {
            uiTransient.notify(errorMessage(error), 'error')
        }
    }

    function closeCommitView() {
        selectedFile.value = null
        selectedCommit.value = null
        selectedStash.value = null
    }
</script>

<template>
    <div
        class="app"
        :style="{
            '--sidebar-width': `${panelWidths.sidebar}px`,
            '--right-panel-width': `${panelWidths.right}px`,
            '--terminal-height': `${terminalStore.terminalHeight}px`,
        }">
        <!--
            The app shell also stays mounted while a workspace switch is in flight
            (`switchingWorkspace`): `switchWorkspace` empties `tabs` before it reopens the destination,
            so `repo` goes null mid-switch, and `v-if="repo"` alone would unmount this whole subtree —
            throwing away the Changes panel's commit-message draft and the graph's scroll position.
            `v-show` hides it instead, so only the empty state is on screen for that gap.
        -->
        <template v-if="repo || switchingWorkspace">
            <TabBar
                :tabs="tabs"
                :active-index="activeTab"
                :repo="repo"
                :refresh="repoStore.refresh"
                @select="index => repoStore.setActive(index)"
                @close="repoStore.closeTab($event)"
                @reorder="(from, to) => repoStore.reorderTabs(from, to)"
                @create-stash="stashCreateOpen = true"
                @open-local="openNewRepo"
                @clone="cloneOpen = true"
                @kill-terminals="confirmCloseTerminal" />
            <div
                v-show="!!repo"
                class="app-shell">
                <div
                    ref="sidebarHost"
                    class="sidebar-host"
                    :class="{ mini: ui.sidebarMini, 'peek-open': sidebarPeekOpen, 'mode-switch': sidebarModeSwitching }"
                    @mouseenter="onSidebarHostEnter"
                    @mouseleave="onSidebarHostLeave"
                    @keydown.escape="onSidebarHostEscape">
                    <SidebarRail
                        v-if="repo && ui.sidebarMini"
                        :active-section="sidebarPeekSection"
                        :open="sidebarPeekOpen"
                        @open-section="openSidebarSection" />
                    <Sidebar
                        v-if="repo"
                        ref="sidebarRef"
                        :repo="repo"
                        :refresh="repoStore.refresh"
                        @interactive-rebase="rebaseBase = $event"
                        @cherry-pick="cherryPickOnto"
                        @merge-branch="mergeBranchOnto"
                        @create-tag="tagTarget = $event" />
                    <!-- Sits in the gutter between the sidebar and the graph and punches a
                         canvas-coloured ring through both card edges, so it reads as a hole in the
                         boundary. It cannot live inside `.sidebar` (that box clips, and the mini
                         panel's clip-path reveal would cut it off), and it stays a child of the host
                         so hovering it never trips the peek's mouseleave. -->
                    <button
                        type="button"
                        class="sidebar-mini-btn"
                        :title="ui.sidebarMini ? 'Expand sidebar (Ctrl+B)' : 'Mini sidebar (Ctrl+B)'"
                        :aria-label="ui.sidebarMini ? 'Expand sidebar' : 'Collapse sidebar to mini'"
                        @click="toggleSidebarMini()">
                        <!-- one chevron, turned by CSS in mini mode, so the switch reads as the arrow flipping -->
                        <i-lucide-chevron-left
                            width="16"
                            height="16" />
                    </button>
                </div>
                <div
                    v-if="!ui.sidebarMini"
                    class="panel-splitter"
                    role="separator"
                    aria-orientation="vertical"
                    aria-label="Resize sidebar"
                    :aria-valuenow="panelWidths.sidebar"
                    :aria-valuemin="SIDEBAR_MIN_WIDTH"
                    :aria-valuemax="SIDEBAR_MAX_WIDTH"
                    tabindex="0"
                    @mousedown="event => beginResize('left', event)"
                    @keydown="resizePanelByKey('left', $event)" />
                <div
                    v-if="loadingRepoVisible"
                    class="busy-overlay">
                    <div class="busy-card">
                        <ThinkSpinner suffix="Loading repository…" />
                    </div>
                </div>
                <div class="app-main">
                    <div class="app-body">
                        <div class="center-column">
                            <GraphView
                                ref="graphView"
                                v-show="!isExpandedTerminal(activeRepoPath ?? '')"
                                :commits="commits"
                                :has-more="hasMore"
                                :commit-open="!!selectedCommit || !!selectedStash"
                                :hide-to-top="!!(selectedFile || selectedConflict || historyFile || blameFile || previewFile)"
                                @select-commit="selectCommit"
                                @load-more="repoStore.loadMore()"
                                @checkout="checkoutCommit"
                                @checkout-branch="checkoutBranchFromMenu"
                                @create-branch="createBranchAt"
                                @create-tag="tagTarget = $event"
                                @cherry-pick="cherryPickCommit"
                                @squash="squashTarget = $event"
                                @revert="revertCommit"
                                @reset-soft="commit => resetTo(commit, 'soft')"
                                @reset-hard="commit => resetTo(commit, 'hard')"
                                @toggle-terminal="toggleTerminal" />
                            <!--
                                The docked strip always floats over the columns, so its drag handle lives in `.app`
                                too and matches the strip's own width (Sidebar + Graph, or all three).
                            -->
                            <Teleport to=".app">
                                <div
                                    v-if="
                                        activeRepoPath &&
                                        terminalStore.panelVisible(activeRepoPath) &&
                                        !terminalStore.isExpanded(activeRepoPath)
                                    "
                                    class="terminal-splitter"
                                    :class="ui.terminalFullWidth ? 'terminal-splitter-full' : 'terminal-splitter-wide'"
                                    role="separator"
                                    aria-orientation="horizontal"
                                    aria-label="Resize terminal panel"
                                    :aria-valuenow="terminalStore.terminalHeight"
                                    :aria-valuemin="120"
                                    :aria-valuemax="terminalMaxHeight"
                                    tabindex="0"
                                    @mousedown="beginTerminalResize"
                                    @keydown="resizeTerminalByKey" />
                            </Teleport>
                            <!--
                                One panel per repo that owns a shell, kept mounted for the whole session:
                                hidden repos keep their xterm buffers and pty alive across repo switches,
                                workspace switches and the panel toggle. Expanded panels teleport into
                                `.app` to float over the graph without moving the repo tab bar, and the
                                docked strip teleports there too — it always floats over the bottom of the
                                columns (Sidebar + Graph by default, all three with Settings → Terminal →
                                Full window) instead of nesting inside the graph column.
                            -->
                            <template
                                v-for="path in terminalPaths"
                                :key="path">
                                <Teleport
                                    to=".app"
                                    :disabled="!isTerminalVisible(path)">
                                    <TerminalPanel
                                        v-show="isTerminalVisible(path)"
                                        :ref="
                                            el =>
                                                (terminalPanels[path] = el as {
                                                    focusActive: () => void
                                                    renameActive: () => void
                                                    renameActivePane: () => void
                                                } | null)
                                        "
                                        :repo-path="path"
                                        :expanded="isExpandedTerminal(path)"
                                        :visible="isTerminalVisible(path)"
                                        :class="{
                                            'terminal-overlay': isExpandedTerminal(path),
                                            'terminal-overlay-window': isExpandedTerminal(path) && ui.terminalFullWidth,
                                            'terminal-docked-wide':
                                                !isExpandedTerminal(path) && !ui.terminalFullWidth && isTerminalVisible(path),
                                            'terminal-docked-full':
                                                !isExpandedTerminal(path) && ui.terminalFullWidth && isTerminalVisible(path),
                                        }"
                                        :style="isExpandedTerminal(path) ? undefined : { height: `${terminalStore.terminalHeight}px` }"
                                        @add-tab="addTerminalTab(path)"
                                        @close="confirmCloseTerminal(path)"
                                        @close-tab="id => confirmCloseTerminalTab(path, id)"
                                        @close-group="groupId => confirmCloseTerminalGroup(path, groupId)"
                                        @exit="id => handleTerminalExit(path, id)"
                                        @toggle-expand="toggleTerminalExpand(path)"
                                        @hide="terminalStore.hideTerminals(path)" />
                                </Teleport>
                            </template>
                        </div>
                        <div
                            class="panel-splitter"
                            role="separator"
                            aria-orientation="vertical"
                            aria-label="Resize changes panel"
                            :aria-valuenow="panelWidths.right"
                            :aria-valuemin="RIGHT_PANEL_MIN_WIDTH"
                            :aria-valuemax="RIGHT_PANEL_MAX_WIDTH"
                            tabindex="0"
                            @mousedown="event => beginResize('right', event)"
                            @keydown="resizePanelByKey('right', $event)" />
                        <div
                            class="right-pane"
                            :style="{ width: `${panelWidths.right}px`, flexBasis: `${panelWidths.right}px` }">
                            <FilePanel
                                :files="selectedStash ? repoStore.stashFiles : selectedCommit ? repoStore.commitFiles : (repo?.files ?? [])"
                                :mode="selectedStash ? 'stash' : selectedCommit ? 'commit' : 'workdir'"
                                :loading="repoStore.loadingCommitDetails"
                                :commit-hash="selectedStash?.hash ?? selectedCommit?.hash"
                                :selected="selectedFile ?? (selectedConflict ? { path: selectedConflict.path, staged: true } : null)"
                                :commit-message="selectedStash ? selectedStash.message : repoStore.commitMessage"
                                :commit-author="selectedStash ? '' : repoStore.commitAuthor"
                                :commit-date="selectedStash ? selectedStash.date : repoStore.commitDate"
                                :refresh="repoStore.refresh"
                                :refresh-status="repoStore.refreshIndexStatus"
                                @select="selectFilePanel"
                                @show-history="historyFile = $event"
                                @show-blame="blameFile = $event"
                                @show-preview="previewFile = $event"
                                @close-commit="closeCommitView" />
                        </div>
                    </div>
                </div>
            </div>
        </template>
        <div
            v-if="!repo && !switchingWorkspace"
            class="app-empty">
            <span class="app-empty-icon">
                <img
                    :src="canoIcon"
                    alt="Git Cano"
                    class="app-empty-logo" />
            </span>
            <strong>Welcome to Git Cano</strong>
            <p class="app-empty-subtitle">Open a repository to see its graph, changes and branches.</p>
            <div class="app-empty-cards">
                <button
                    class="app-empty-card"
                    @click="openNewRepo">
                    <span class="app-empty-card-icon">
                        <i-catppuccin-folder-open
                            width="20"
                            height="20"
                            aria-hidden="true" />
                    </span>
                    <span class="app-empty-card-text">
                        <strong>Open from local</strong>
                        <span>Pick a folder that is already a Git repository</span>
                    </span>
                    <kbd>{{ formatCombo(ui.getShortcut('openRepo')) }}</kbd>
                </button>
                <button
                    class="app-empty-card"
                    @click="cloneOpen = true">
                    <span class="app-empty-card-icon">
                        <i-codicon-cloud-download
                            width="20"
                            height="20"
                            aria-hidden="true" />
                    </span>
                    <span class="app-empty-card-text">
                        <strong>Clone from URL</strong>
                        <span>Copy a remote repository to this computer</span>
                    </span>
                    <kbd>{{ formatCombo(ui.getShortcut('cloneRepo')) }}</kbd>
                </button>
            </div>
            <div
                v-if="showEmptyWorkspace"
                class="app-empty-workspace">
                <span class="app-empty-workspace-label">Workspace</span>
                <WorkspaceButton />
            </div>
            <p class="app-empty-hint">
                Press <kbd>{{ formatCombo(ui.getShortcut('commandPalette')) }}</kbd> for every command
            </p>
        </div>
        <ConflictView
            v-if="selectedConflict && repo"
            ref="conflictView"
            class="diff-overlay"
            :style="{ right: `${panelWidths.right + 14}px` }"
            :file="selectedConflict"
            :refresh="repoStore.refresh"
            @close="selectedConflict = null" />
        <DiffView
            v-if="selectedFile && repo"
            ref="diffView"
            class="diff-overlay"
            :style="{ right: `${panelWidths.right + 14}px` }"
            :file="selectedFile"
            :commit-hash="selectedStash ? undefined : (selectedCommit?.hash ?? undefined)"
            :stash-hash="selectedStash?.hash ?? undefined"
            :refresh="repoStore.refresh"
            @close="selectedFile = null"
            @show-preview="previewFile = $event" />
        <RebaseEditor
            v-if="rebaseBase"
            :base-ref="rebaseBase"
            @cancel="rebaseBase = null"
            @done="
                message => {
                    rebaseBase = null
                    void repoStore.refresh()
                    void notifyUndoable(repoStore.repo?.path, message)
                }
            "
            @paused="
                message => {
                    rebaseBase = null
                    void repoStore.refresh()
                    uiTransient.notify(message, 'warning')
                }
            " />
        <FileHistoryModal
            v-if="historyFile"
            class="diff-overlay"
            :style="{ right: `${panelWidths.right + 14}px` }"
            :file="historyFile"
            @close="historyFile = null" />
        <BlameModal
            v-if="blameFile"
            class="diff-overlay"
            :style="{ right: `${panelWidths.right + 14}px` }"
            :file="blameFile"
            @show-commit="showBlameCommitInGraph"
            @close="blameFile = null" />
        <FilePreviewModal
            v-if="previewFile"
            ref="previewModal"
            class="diff-overlay"
            :style="{ right: `${panelWidths.right + 14}px` }"
            :file="previewFile"
            :commit-hash="selectedStash ? undefined : (selectedCommit?.hash ?? undefined)"
            :stash-hash="selectedStash?.hash ?? undefined"
            @close="previewFile = null" />
        <TagCreateModal
            v-if="tagTarget"
            :commit="tagTarget"
            @close="tagTarget = null" />
        <SquashModal
            v-if="squashTarget"
            :commit="squashTarget"
            @close="squashTarget = null"
            @complete="squashTarget = null" />
        <StashCreateModal
            v-if="stashCreateOpen"
            @close="stashCreateOpen = false" />
        <CloneRepoModal
            v-if="cloneOpen"
            @close="cloneOpen = false" />
        <ToolsModal
            v-if="toolsOpen"
            :initial-tab="repoStore.toolsTab"
            :refresh="repoStore.refresh"
            @close="closeTools" />
        <ReflogModal
            v-if="repoStore.reflogOpen"
            @close="repoStore.reflogOpen = false" />
        <CommandPalette
            v-if="repoStore.commandPaletteOpen"
            @close="repoStore.commandPaletteOpen = false"
            @open-repo="openNewRepo"
            @toggle-terminal="toggleTerminal"
            @kill-all-terminals="killAllTerminals"
            @create-stash="stashCreateOpen = true" />
        <ChangelogModal
            v-if="updater.changelogOpen"
            @close="updater.changelogOpen = false" />
        <ShortcutsModal
            v-if="repoStore.shortcutsOpen"
            @close="repoStore.shortcutsOpen = false" />
        <ErrorDialog
            :message="uiTransient.errorDialog"
            @close="uiTransient.closeErrorDialog()" />
        <div
            v-if="uiTransient.busy"
            class="busy-overlay">
            <div class="busy-card">
                <ThinkSpinner :suffix="uiTransient.busy" />
            </div>
        </div>
        <ConfirmDialog />
        <PromptDialog />
        <SwitchDialog />
        <div class="toast-stack">
            <TransitionGroup name="toast">
                <div
                    v-for="t in uiTransient.toasts"
                    :key="t.id"
                    class="toast"
                    :class="[`toast-${t.type}`, { paused: t.paused }]"
                    role="status"
                    @mouseenter="uiTransient.pauseToast(t.id)"
                    @mouseleave="uiTransient.resumeToast(t.id)">
                    <!-- Design 6 "Segmented": kind segment · message · action · close, like the tab bar's sync control -->
                    <span class="toast-kind">
                        <component
                            :is="TOAST_KINDS[t.type].icon"
                            width="13"
                            height="13"
                            aria-hidden="true" />
                        <span class="toast-kind-label">{{ TOAST_KINDS[t.type].label }}</span>
                    </span>
                    <span class="toast-message">{{ t.message }}</span>
                    <template v-if="t.action">
                        <span
                            class="toast-sep"
                            aria-hidden="true" />
                        <button
                            class="toast-action"
                            @click="uiTransient.runToastAction(t.id)">
                            <i-lucide-undo-2
                                width="13"
                                height="13" />
                            {{ t.action.label }}
                        </button>
                    </template>
                    <span
                        class="toast-sep"
                        aria-hidden="true" />
                    <button
                        class="toast-close"
                        title="Dismiss"
                        @click="uiTransient.dismissToast(t.id)">
                        <!-- The countdown ring wraps the close button, so the X also shows the time left -->
                        <svg
                            class="toast-ring"
                            width="20"
                            height="20"
                            viewBox="0 0 28 28"
                            aria-hidden="true">
                            <circle
                                class="toast-ring-track"
                                cx="14"
                                cy="14"
                                r="13" />
                            <circle
                                class="toast-ring-progress"
                                cx="14"
                                cy="14"
                                r="13"
                                pathLength="100"
                                :style="{ '--toast-life': `${t.durationMs}ms` }" />
                        </svg>
                        <i-lucide-x
                            class="toast-close-x"
                            width="11"
                            height="11"
                            aria-hidden="true" />
                    </button>
                </div>
            </TransitionGroup>
        </div>
        <Transition name="splash">
            <div
                v-if="splashVisible"
                class="splash-screen">
                <WorkspaceSwitchSplash
                    v-if="switchSplashVisible"
                    v-bind="workspaceSwitch" />
                <div
                    v-else
                    class="splash-card">
                    <div class="splash-logo">
                        <img
                            :src="canoIcon"
                            alt="Git Cano"
                            class="splash-logo-image" />
                    </div>
                    <strong class="splash-title">Git Cano</strong>
                    <KittScanner />
                    <span class="splash-muted">Restoring your repositories…</span>
                </div>
            </div>
        </Transition>
    </div>
</template>
