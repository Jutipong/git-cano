<script setup lang="ts">
    import { errorMessage } from '@shared/errors'
    import { computed, inject, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue'
    import IFluentEmojiFlatRobot from '~icons/fluent-emoji-flat/robot'
    import IIconParkOutlineChange from '~icons/icon-park-outline/change'
    import ILucideArrowUp from '~icons/lucide/arrow-up'
    import ILucideCheck from '~icons/lucide/check'
    import ILucideChevronDown from '~icons/lucide/chevron-down'
    import ILucideChevronRight from '~icons/lucide/chevron-right'
    import ILucideCopy from '~icons/lucide/copy'
    import ILucideEye from '~icons/lucide/eye'
    import ILucideEyeOff from '~icons/lucide/eye-off'
    import ILucideFileDiff from '~icons/lucide/file-diff'
    import ICodiconFolder from '~icons/codicon/folder'
    import ILucideFolderTree from '~icons/lucide/folder-tree'
    import ILucideList from '~icons/lucide/list'
    import ILucideListTree from '~icons/lucide/list-tree'
    import ILucideMinus from '~icons/lucide/minus'
    import ILucidePlus from '~icons/lucide/plus'
    import ILucideRefreshCw from '~icons/lucide/refresh-cw'
    import ILucideRotateCcw from '~icons/lucide/rotate-ccw'
    import ILucideX from '~icons/lucide/x'
    import IMageMessageDots from '~icons/mage/message-dots'
    import IStreamlineFlexColorArtificialIntelligenceBrainChipFlat from '~icons/streamline-flex-color/artificial-intelligence-brain-chip-flat'

    import { useAiStore } from '../stores/ai'
    import { useRepoStore } from '../stores/repo'
    import { useUiStore, type AiCommitMode } from '../stores/ui'
    import { useUiTransientStore, type ToastKind } from '../stores/uiTransient'
    import { confirmDialog } from '../utils/confirm'
    import { buildTree, flattenTree, type TreeRow } from '../utils/fileTree'
    import { formatDatePattern } from '../utils/format'
    import { handleListKeydown } from '../utils/listKeyboard'
    import { beginPersistenceBurst, endPersistenceBurst } from '../utils/persistStorage'
    import { isConflicted } from '../utils/status'
    import { notifyUndoable } from '../utils/undo'
    import { buildPrefix, windowFor } from '../utils/virtual'
    import CloseXIcon from './CloseXIcon.vue'
    import CollapseAllButton from './CollapseAllButton.vue'
    import FileContextMenu, { type FileMenuState } from './FileContextMenu.vue'
    import ThinkSpinner from './ThinkSpinner.vue'
    import ToTopIcon from './ToTopIcon.vue'

    import type { CommitFile, FileEntry } from '@shared/types'

    interface Props {
        files: FileEntry[] | CommitFile[]
        selected: { path: string; staged: boolean } | null
        refresh: () => Promise<unknown>
        /** Status-only refresh for index/worktree actions (stage, unstage, discard) — see repoStore.refreshIndexStatus. */
        refreshStatus?: () => Promise<unknown>
        mode?: 'workdir' | 'commit' | 'stash'
        loading?: boolean
        commitHash?: string
        commitMessage?: string
        commitAuthor?: string
        commitDate?: string
    }
    const props = withDefaults(defineProps<Props>(), {
        mode: 'workdir',
        loading: false,
        commitHash: '',
        commitMessage: '',
        commitAuthor: '',
        commitDate: '',
    })
    const emit = defineEmits<{
        (e: 'select', sel: { path: string; staged: boolean } | null): void
        (e: 'show-history', path: string): void
        (e: 'show-blame', path: string): void
        (e: 'show-preview', path: string): void
        (e: 'close-commit'): void
    }>()
    const notify = inject<(m: string, t?: ToastKind) => void>('notify', () => {})
    const uiTransient = useUiTransientStore()
    const pending = ref(false)

    const commitDateText = computed(() =>
        props.commitDate ? formatDatePattern(props.commitDate, ui.commitDateFormat.trim() || 'dd/MM/yyyy HH:mm') : ''
    )

    function copyHash() {
        if (!props.commitHash) return
        navigator.clipboard
            .writeText(props.commitHash)
            .then(() => notify('Hash copied', 'success'))
            .catch(() => notify('Copy failed', 'error'))
    }

    const isWorkdir = computed(() => props.mode === 'workdir')
    const isDetails = computed(() => props.mode !== 'workdir')
    const isUntracked = (file: FileEntry) => file.unstaged === '?'
    const staged = computed(() =>
        isWorkdir.value
            ? (props.files as FileEntry[]).filter(
                  file => file.staged !== ' ' && file.staged !== '' && !isConflicted(file) && !isUntracked(file)
              )
            : []
    )
    const untracked = computed(() => (isWorkdir.value ? (props.files as FileEntry[]).filter(isUntracked) : []))
    const unstaged = computed(() =>
        isWorkdir.value
            ? (props.files as FileEntry[]).filter(file => !isUntracked(file) && (file.staged === ' ' || file.staged === ''))
            : []
    )
    const commitFileList = computed(() => (isWorkdir.value ? [] : (props.files as CommitFile[])))
    const allPaths = ref<string[]>([])
    /** Set when a new all-files view starts: its folders fold once the list arrives, because the list is loaded after the switch. */
    let collapseAllOnLoad = false
    let allFilesRequest = 0
    const showIgnored = ref(false)
    /** Set when "Show ignored" turns on: the folders it adds start folded once the list arrives. */
    let collapseIgnoredOnLoad = false
    /** Only the toggle turns this on: a refresh after stage/commit reloads the list without flashing a spinner. */
    const loadingIgnored = ref(false)
    const ignoredPaths = ref<string[]>([])
    /** Ignored folders the user opened, each with its one level of entries. */
    const openIgnoredFolders = reactive(new Map<string, string[]>())
    const toIgnoredEntry = (path: string) => ({ path, staged: '', unstaged: '' })
    const ignoredSet = computed(
        () => new Set(isWorkdir.value ? [...ignoredPaths.value, ...[...openIgnoredFolders.values()].flat()] : [])
    )
    const ignoredFiles = computed(() => (isWorkdir.value ? ignoredPaths.value.map(toIgnoredEntry) : []))
    const allFiles = computed(() => {
        const paths = new Set(allPaths.value)
        if (isWorkdir.value) {
            const changed = new Map((props.files as FileEntry[]).map(file => [file.path, file]))
            return [...paths].map(path => changed.get(path) ?? { path, staged: '', unstaged: '' })
        }
        const changed = new Map((props.files as CommitFile[]).map(file => [file.path, file]))
        return [...paths].map(path => changed.get(path) ?? { path, status: '', additions: 0, deletions: 0 })
    })
    const commitTotals = computed(() => {
        if (!commitFileList.value.length) return null
        return commitFileList.value.reduce(
            (acc, file) => ({
                additions: acc.additions + file.additions,
                deletions: acc.deletions + file.deletions,
            }),
            { additions: 0, deletions: 0 }
        )
    })
    const ui = useUiStore()
    const ai = useAiStore()
    const commitModel = computed(() => {
        const models = ai.provider === 'openrouter' ? ai.config.openrouter.models : ai.config.opencodeGo.models
        return models.find(model => model.id === ai.modelId) ?? null
    })
    const commitModelName = computed(() => {
        const providerName = ai.provider === 'openrouter' ? 'OpenRouter' : 'OpenCode Go'
        return `${providerName}: ${commitModel.value?.name ?? ai.modelId}`
    })
    const commitModelShortName = computed(() => commitModel.value?.name ?? ai.modelId)
    const AI_MODE_OPTIONS: { value: AiCommitMode; label: string }[] = [
        { value: 'off', label: 'Generate Only' },
        { value: 'commit', label: 'Auto Commit' },
        { value: 'commit-push', label: 'Auto Commit & Push' },
    ]
    const aiModeLabel = (mode: AiCommitMode) => AI_MODE_OPTIONS.find(option => option.value === mode)?.label ?? ''
    const commitModelLabel = computed(() =>
        ui.aiCommitMode === 'off' ? commitModelName.value : `${commitModelName.value} ${aiModeLabel(ui.aiCommitMode)}`
    )
    const aiMenuOpen = ref(false)
    const aiMenuRoot = ref<HTMLElement | null>(null)
    const aiMenuStyle = computed(() => {
        const rect = aiMenuRoot.value?.getBoundingClientRect()
        if (!rect) return {}
        return {
            right: `${Math.max(8, window.innerWidth - rect.right)}px`,
            bottom: `${Math.max(8, window.innerHeight - rect.top + 8)}px`,
        }
    })
    function selectAiMode(mode: AiCommitMode) {
        ui.aiCommitMode = mode
        aiMenuOpen.value = false
    }
    function onAiMenuMouseDown(event: MouseEvent) {
        if (aiMenuOpen.value && aiMenuRoot.value && !aiMenuRoot.value.contains(event.target as Node)) aiMenuOpen.value = false
    }
    function onAiMenuKeyDown(event: KeyboardEvent) {
        if (event.key === 'Escape') aiMenuOpen.value = false
    }
    onMounted(() => {
        document.addEventListener('mousedown', onAiMenuMouseDown)
        document.addEventListener('keydown', onAiMenuKeyDown)
    })
    onBeforeUnmount(() => {
        document.removeEventListener('mousedown', onAiMenuMouseDown)
        document.removeEventListener('keydown', onAiMenuKeyDown)
    })
    const message = ref('')
    const repoStore = useRepoStore()
    const repoState = computed(() => repoStore.repoState)
    const isMerging = computed(() => repoState.value.merging)
    const isRebasing = computed(() => repoState.value.rebasing)
    const isCherryPicking = computed(() => repoState.value.cherryPicking)
    const inConflictFlow = computed(() => isMerging.value || isRebasing.value || isCherryPicking.value)
    const conflictedFiles = computed(() => (isWorkdir.value ? (props.files as FileEntry[]).filter(isConflicted) : []))

    function markResolved(file: FileEntry) {
        void runIndex(() => window.api.markResolved([file.path]), `${file.path}: resolved`)
    }
    function markAllResolved() {
        const count = conflictedFiles.value.length
        void runIndex(() => window.api.markResolved(conflictedFiles.value.map(file => file.path)), `Marked ${count} files resolved`)
    }
    function continueMerge() {
        void run(() => window.api.continueMerge(), 'Merge completed', 'Completing merge…')
    }
    function abortMerge() {
        void run(() => window.api.abortMerge(), 'Merge aborted', 'Aborting merge…')
    }
    async function continueRebase() {
        if (pending.value) return
        pending.value = true
        try {
            const result = await uiTransient.withBusy(() => window.api.rebaseContinue(), 'Continuing rebase…')
            await props.refresh()
            await loadAllFiles()
            if (result.completed) {
                if (result.undoable) void notifyUndoable(repoStore.repo?.path, 'Rebase complete')
                else notify('Rebase complete', 'success')
            } else notify('Conflicts remain — resolve them and continue', 'warning')
        } catch (error) {
            notify(errorMessage(error), 'error')
        } finally {
            pending.value = false
        }
    }
    async function abortRebase() {
        if (pending.value) return
        pending.value = true
        try {
            await uiTransient.withBusy(() => window.api.rebaseAbort(), 'Aborting rebase…')
            await props.refresh()
            await loadAllFiles()
            notify('Rebase aborted', 'success')
        } catch (error) {
            notify(errorMessage(error), 'error')
        } finally {
            pending.value = false
        }
    }
    async function amendStoppedCommit() {
        const text = message.value.trim()
        if (!text) {
            notify('Enter a commit message to amend with', 'warning')
            return
        }
        const ok = await run(() => window.api.commitWithAmend(text, true), 'Commit amended')
        if (ok) message.value = ''
    }
    function continueCherryPick() {
        void run(() => window.api.cherryPickContinue(), 'Cherry-pick continued', 'Continuing cherry-pick…')
    }
    function abortCherryPick() {
        void run(() => window.api.cherryPickAbort(), 'Cherry-pick aborted', 'Aborting cherry-pick…')
    }
    function continueFlow() {
        if (isRebasing.value) return continueRebase()
        if (isCherryPicking.value) return continueCherryPick()
        return continueMerge()
    }
    function abortFlow() {
        if (isRebasing.value) return abortRebase()
        if (isCherryPicking.value) return abortCherryPick()
        return abortMerge()
    }
    const continueIdleLabel = computed(() =>
        isRebasing.value ? 'Continue rebase' : isCherryPicking.value ? 'Continue cherry-pick' : 'Continue merge'
    )
    const continueBusyLabel = computed(() => (isMerging.value && !isCherryPicking.value ? 'Merging…' : 'Continuing…'))
    const abortLabel = computed(() => (isRebasing.value ? 'Abort rebase' : isCherryPicking.value ? 'Abort cherry-pick' : 'Abort merge'))
    watch(
        () => repoStore.repo?.path,
        () => {
            message.value = ''
            openIgnoredFolders.clear()
        }
    )
    const menu = ref<FileMenuState | null>(null)
    const generating = ref(false)
    const generatingRepo = ref<string | null>(null)

    async function cancelGenerate() {
        try {
            await window.api.ai.cancelGenerate(generatingRepo.value ?? undefined)
        } catch (error) {
            notify(errorMessage(error), 'error')
        }
    }

    /** Folded folders of the changed groups (staged / unstaged / commit), kept apart from the all-files tree's own set. */
    const collapsedDirs = reactive(new Set<string>())
    const collapsedAllDirs = reactive(new Set<string>())
    function collapsedSetFor(group: string): Set<string> {
        return group === 'all' ? collapsedAllDirs : collapsedDirs
    }
    function dirKey(group: string, path: string) {
        return `${group}:${path}`
    }
    function isDirCollapsed(group: string, path: string) {
        return collapsedSetFor(group).has(dirKey(group, path))
    }
    function toggleDir(group: string, path: string) {
        const collapsed = collapsedSetFor(group)
        const key = dirKey(group, path)
        if (collapsed.has(key)) collapsed.delete(key)
        else collapsed.add(key)
    }
    function expandFileDir(row: HTMLElement): boolean {
        if (!row.hasAttribute('aria-expanded')) return false
        if (row.getAttribute('aria-expanded') === 'false') row.click()
        return true
    }
    function collapseFileDir(row: HTMLElement): boolean {
        if (!row.hasAttribute('aria-expanded')) return false
        if (row.getAttribute('aria-expanded') === 'true') row.click()
        return true
    }
    /** Every folder that exists in a file set (including nested ones hidden inside collapsed folders). */
    function dirPaths(files: { path: string }[]): string[] {
        const dirs = new Set<string>()
        for (const file of files) {
            const parts = file.path.replace(/\/$/, '').split('/')
            for (let i = 1; i < parts.length; i++) dirs.add(parts.slice(0, i).join('/'))
        }
        return [...dirs]
    }
    const allDirPaths = computed(() => dirPaths(allFiles.value))
    const stagedDirPaths = computed(() => dirPaths(staged.value))
    const unstagedDirPaths = computed(() => dirPaths([...unstaged.value, ...untracked.value]))
    const commitDirPaths = computed(() => dirPaths(commitFileList.value))
    const ignoredDirPaths = computed(() => dirPaths(ignoredFiles.value))
    /** Derived from the group's collapsed set so manually collapsed folders stay in sync. Each group collapses on its own. */
    function allDirsCollapsed(group: string, paths: string[]): boolean {
        return paths.length > 0 && paths.every(path => isDirCollapsed(group, path))
    }
    /** Whole group-header label is clickable only when collapsing actually does something. */
    function canToggleAll(paths: string[]): boolean {
        return ui.fileViewMode === 'tree' && paths.length > 0
    }
    function toggleAllDirs(group: string, paths: string[]) {
        const collapsedSet = collapsedSetFor(group)
        const collapsed = allDirsCollapsed(group, paths)
        for (const path of paths) {
            const key = dirKey(group, path)
            if (collapsed) collapsedSet.delete(key)
            else collapsedSet.add(key)
        }
    }
    /** The collapsed set `flattenTree` expects only holds this group's folder paths. */
    function collapsedForGroup(group: string): Set<string> {
        const prefix = `${group}:`
        const collapsed = new Set<string>()
        for (const key of collapsedSetFor(group)) {
            if (key.startsWith(prefix)) collapsed.add(key.slice(prefix.length))
        }
        return collapsed
    }
    function toggleViewMode() {
        ui.fileViewMode = ui.fileViewMode === 'tree' ? 'flat' : 'tree'
    }
    async function loadAllFiles() {
        const request = ++allFilesRequest
        const mode = props.mode
        const commitHash = props.commitHash
        const repoPath = repoStore.repo?.path
        const wantsAll = ui.fileFilterMode === 'all'
        // Ignored files show in both the all-files and the changed view, but only for the working directory.
        const wantsIgnored = showIgnored.value && mode === 'workdir'
        if (!wantsIgnored) openIgnoredFolders.clear()
        // No active repo (a workspace switch empties the tab bar while the panel stays mounted):
        // `listFiles` targets whatever repo main considers active — never ask for a stale one.
        if (!repoPath || (!wantsAll && !wantsIgnored)) {
            allPaths.value = []
            ignoredPaths.value = []
            loadingIgnored.value = false
            return
        }
        try {
            const [paths, ignored] = await Promise.all([
                wantsAll ? window.api.listFiles(mode !== 'workdir' ? commitHash || undefined : undefined) : Promise.resolve([]),
                wantsIgnored ? window.api.listIgnored(repoPath) : Promise.resolve([]),
            ])
            if (
                request !== allFilesRequest ||
                (ui.fileFilterMode === 'all') !== wantsAll ||
                props.mode !== mode ||
                props.commitHash !== commitHash ||
                repoStore.repo?.path !== repoPath
            )
                return
            allPaths.value = [...new Set(paths)]
            ignoredPaths.value = ignored
            for (const folder of openIgnoredFolders.keys()) void loadIgnoredFolder(folder)
            if (wantsAll && collapseAllOnLoad) {
                collapseAllOnLoad = false
                collapsedAllDirs.clear()
                for (const path of allDirPaths.value) collapsedAllDirs.add(dirKey('all', path))
            }
            if (wantsIgnored && collapseIgnoredOnLoad) {
                collapseIgnoredOnLoad = false
                collapseIgnoredDirs()
            }
        } catch (error) {
            if (request !== allFilesRequest) return
            allPaths.value = []
            ignoredPaths.value = []
            notify(errorMessage(error), 'error')
        } finally {
            // A newer request owns the indicator once it has started.
            if (request === allFilesRequest) loadingIgnored.value = false
        }
    }

    // Each new view of the all-files list (entering it, another commit, another repo) opens folded; a plain refresh keeps the folds.
    watch(
        [() => ui.fileFilterMode, () => props.mode, () => props.commitHash, () => repoStore.repo?.path],
        () => {
            collapseAllOnLoad = true
            void loadAllFiles()
        },
        { immediate: true }
    )

    /** Folds every folder the ignored entries add. In the all-files tree a folder that also holds normal files keeps its fold. */
    function collapseIgnoredDirs() {
        const normalDirs = new Set(allDirPaths.value)
        for (const path of ignoredDirPaths.value) {
            collapsedDirs.add(dirKey('ignored', path))
            if (!normalDirs.has(path)) collapsedAllDirs.add(dirKey('all', path))
        }
    }

    watch(showIgnored, show => {
        collapseIgnoredOnLoad = show
        loadingIgnored.value = show
        void loadAllFiles()
    })

    /** About five rows. Sooner than the graph's eight, because this list is short and may not scroll far. */
    const TO_TOP_AFTER_PX = 28 * 5
    const fileGroups = ref<HTMLElement | null>(null)
    const showToTop = ref(false)
    function onFileGroupsScroll() {
        showToTop.value = (fileGroups.value?.scrollTop ?? 0) > TO_TOP_AFTER_PX
        syncFileScroll()
    }
    /** Same 160ms ease-out as the to-top buttons of the graph and the diff view. */
    function scrollToTop() {
        const list = fileGroups.value
        if (!list) return
        const from = list.scrollTop
        const start = performance.now()
        const step = (now: number) => {
            const progress = Math.min((now - start) / 160, 1)
            list.scrollTop = from * Math.pow(1 - progress, 3)
            if (progress < 1) requestAnimationFrame(step)
        }
        requestAnimationFrame(step)
    }

    async function refreshPanel() {
        if (pending.value) return
        pending.value = true
        try {
            await props.refresh()
            await loadAllFiles()
        } catch (error) {
            notify(errorMessage(error), 'error')
        } finally {
            pending.value = false
        }
    }

    type AnyRow<T> = TreeRow & { file?: T }
    function makeRows<T extends FileEntry | CommitFile>(files: T[], group: string): AnyRow<T>[] {
        if (ui.fileViewMode === 'flat') {
            return files.map(file => ({
                key: `${group}:${file.path}`,
                kind: 'file' as const,
                name: file.path,
                fullPath: file.path,
                depth: 0,
                file,
            }))
        }
        const byPath = new Map(files.map(file => [file.path, file]))
        return flattenTree(buildTree(files.map(file => file.path)), collapsedForGroup(group), `${group}:`).map(row => ({
            ...row,
            file: row.kind === 'file' ? byPath.get(row.fullPath) : undefined,
        }))
    }

    const stagedRows = computed(() => makeRows(staged.value, 'staged'))
    const unstagedRows = computed(() => makeRows([...unstaged.value, ...untracked.value], 'unstaged'))
    const commitRows = computed(() => makeRows(commitFileList.value, 'commit'))
    /** Ignored entries join only the rows, so the header count stays that of the normal files. */
    const allRows = computed(() =>
        addIgnoredChildren(makeRows<FileEntry | CommitFile>([...allFiles.value, ...ignoredFiles.value], 'all'), 'all')
    )
    const ignoredRows = computed(() => addIgnoredChildren(makeRows(ignoredFiles.value, 'ignored'), 'ignored'))
    const isIgnoredFolder = (path: string) => path.endsWith('/') && ignoredSet.value.has(path)

    // --- Windowed rows ------------------------------------------------------------------------------------------------------------
    // A branch switch can leave thousands of untracked files (a build folder the other branch ignored): rendering every row built
    // ~170k elements and froze the window for seconds. Each group renders only the rows in view (plus overscan) between two spacers
    // that keep its full height; all groups share the one `.file-groups` scroller.
    type RowGroup = 'all' | 'staged' | 'unstaged' | 'ignored' | 'commit'
    const ROW_OVERSCAN_PX = 400
    const ROW_FALLBACK_VIEWPORT_PX = 800
    const DEFAULT_ROW_PITCH = 27
    /** Top spacer of each group — where its rows start inside the scroller. */
    const groupStarts: Partial<Record<RowGroup, HTMLElement>> = {}
    function setGroupStart(group: RowGroup, el: unknown) {
        if (el instanceof HTMLElement) groupStarts[group] = el
        else delete groupStarts[group]
    }
    /** Row pitch (height plus gap) per group and row kind, read from the rendered rows — themes size folder and file rows differently. */
    const rowPitch = ref<Partial<Record<RowGroup, { dir: number; file: number }>>>({})
    const fileScroll = ref({ top: 0, height: 0 })
    const ignoredList = ref<HTMLElement | null>(null)
    const ignoredScroll = ref({ top: 0, height: 0 })
    const groupOffsets = ref<Partial<Record<RowGroup, number>>>({})

    function measureGroupPitch(start: HTMLElement): { dir: number; file: number } | null {
        let dir = 0
        let file = 0
        let previous: Element | null = null
        // The rows sit between the two spacers; the bottom spacer carries no row class, so the walk stops there.
        for (let el = start.nextElementSibling; el; el = el.nextElementSibling) {
            if (!el.matches('.dir-row, .file-row, .commit-file-block')) break
            if (previous) {
                const pitch = el.getBoundingClientRect().top - previous.getBoundingClientRect().top
                if (previous.classList.contains('dir-row')) dir ||= pitch
                else file ||= pitch
                if (dir && file) break
            }
            previous = el
        }
        if (!dir && !file) return null
        return { dir: dir || file, file: file || dir }
    }

    function syncFileScroll() {
        const scroller = fileGroups.value
        if (!scroller) return
        const scrollerTop = scroller.getBoundingClientRect().top
        const offsets: Partial<Record<RowGroup, number>> = {}
        const pitches = { ...rowPitch.value }
        let pitchChanged = false
        for (const [group, start] of Object.entries(groupStarts) as [RowGroup, HTMLElement][]) {
            offsets[group] = start.getBoundingClientRect().top - scrollerTop + scroller.scrollTop
            const measured = measureGroupPitch(start)
            const known = pitches[group]
            if (!measured || (known && Math.abs(known.dir - measured.dir) < 0.5 && Math.abs(known.file - measured.file) < 0.5)) continue
            pitches[group] = measured
            pitchChanged = true
        }
        if (pitchChanged) rowPitch.value = pitches
        groupOffsets.value = offsets
        fileScroll.value = { top: scroller.scrollTop, height: scroller.clientHeight }
        const ignoredScroller = ignoredList.value
        if (ignoredScroller) ignoredScroll.value = { top: ignoredScroller.scrollTop, height: ignoredScroller.clientHeight }
    }

    /** `scroll` and `offset` default to the shared `.file-groups` scroller; the Ignored box passes its own. */
    function windowRows<T>(
        rows: AnyRow<T>[],
        group: RowGroup,
        scroll = fileScroll.value,
        offset = groupOffsets.value[group] ?? 0
    ) {
        const pitch = rowPitch.value[group] ?? { dir: DEFAULT_ROW_PITCH, file: DEFAULT_ROW_PITCH }
        const prefix = buildPrefix(rows.map(row => (row.kind === 'dir' ? pitch.dir : pitch.file)))
        const { start, end, padTop, padBottom } = windowFor(
            prefix,
            scroll.top - offset,
            scroll.height,
            ROW_OVERSCAN_PX,
            ROW_FALLBACK_VIEWPORT_PX
        )
        return { rows: rows.slice(start, end), padTop, padBottom }
    }
    const allView = computed(() => windowRows(allRows.value, 'all'))
    const stagedView = computed(() => windowRows(stagedRows.value, 'staged'))
    const unstagedView = computed(() => windowRows(unstagedRows.value, 'unstaged'))
    // The Ignored box scrolls on its own and its rows start at the top of that scroller.
    const ignoredView = computed(() => windowRows(ignoredRows.value, 'ignored', ignoredScroll.value, 0))
    const commitView = computed(() => windowRows(commitRows.value, 'commit'))

    // Row sets change size without a scroll event (refresh, folder toggles, another commit): re-read offsets once they are rendered.
    watch([allRows, stagedRows, unstagedRows, ignoredRows, commitRows], () => syncFileScroll(), { flush: 'post' })
    let fileGroupsObserver: ResizeObserver | null = null
    onMounted(() => {
        if (!fileGroups.value) return
        fileGroupsObserver = new ResizeObserver(syncFileScroll)
        fileGroupsObserver.observe(fileGroups.value)
    })
    onBeforeUnmount(() => fileGroupsObserver?.disconnect())
    // The Ignored box mounts only while "Show ignored" is on, so it joins the observer when it appears.
    watch(ignoredList, (list, previous) => {
        if (previous) fileGroupsObserver?.unobserve(previous)
        if (list) fileGroupsObserver?.observe(list)
    })

    /** Same as the store default. */
    const IGNORED_DEFAULT_HEIGHT = 160
    const IGNORED_MIN_HEIGHT = 90
    /** Room the file list above keeps when the Ignored box is dragged up. */
    const FILE_LIST_MIN_HEIGHT = 80
    function startResizeIgnored(event: MouseEvent) {
        event.preventDefault()
        beginPersistenceBurst()
        const startY = event.clientY
        const startH = ui.ignoredHeight
        const maxH = Math.max(IGNORED_MIN_HEIGHT, startH + (fileGroups.value?.clientHeight ?? 0) - FILE_LIST_MIN_HEIGHT)
        const onMove = (moveEvent: MouseEvent) => {
            const next = startH + (startY - moveEvent.clientY)
            ui.ignoredHeight = Math.min(maxH, Math.max(IGNORED_MIN_HEIGHT, next))
        }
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

    /** Home/End must reach the very first/last row, not the first/last one that happens to be rendered. */
    function onFileListKeydown(event: KeyboardEvent) {
        // Both lists (the file groups and the Ignored box) share this handler, so the scroller is the one that got the key.
        const scroller = event.currentTarget instanceof HTMLElement ? event.currentTarget : null
        const target = event.target instanceof HTMLElement ? event.target : null
        const jump = event.key === 'Home' || event.key === 'End'
        if (!scroller || !jump || target?.closest('button, input, textarea, select, a')) {
            handleListKeydown(event, '.dir-row, .file-row', { onArrowRight: expandFileDir, onArrowLeft: collapseFileDir })
            return
        }
        event.preventDefault()
        const toEnd = event.key === 'End'
        scroller.scrollTop = toEnd ? scroller.scrollHeight : 0
        syncFileScroll()
        void nextTick(() => {
            const rows = scroller.querySelectorAll<HTMLElement>('.dir-row, .file-row')
            const row = toEnd ? rows[rows.length - 1] : rows[0]
            row?.focus()
        })
    }

    /** Puts the entries of every opened ignored folder right below its row, one indent deeper. */
    function addIgnoredChildren<T extends FileEntry | CommitFile>(rows: AnyRow<T>[], group: string): AnyRow<T | FileEntry>[] {
        return rows.flatMap((row): AnyRow<T | FileEntry>[] => {
            const children = openIgnoredFolders.get(row.fullPath)
            if (row.kind !== 'file' || !children) return [row]
            const names = children.map(child => child.slice(row.fullPath.length))
            const childRows = buildTree(names).map(node => {
                const path = `${row.fullPath}${node.path}`
                return {
                    key: `${group}:${path}`,
                    kind: 'file' as const,
                    name: node.name,
                    fullPath: path,
                    depth: row.depth + 1,
                    file: toIgnoredEntry(path),
                }
            })
            return [row, ...addIgnoredChildren(childRows, group)]
        })
    }

    async function loadIgnoredFolder(folder: string) {
        const repoPath = repoStore.repo?.path
        if (!repoPath) return
        try {
            const children = await window.api.listIgnoredFolder(folder, repoPath)
            if (repoStore.repo?.path === repoPath) openIgnoredFolders.set(folder, children)
        } catch (error) {
            openIgnoredFolders.delete(folder)
            notify(errorMessage(error), 'error')
        }
    }

    /** An ignored folder has no single file to show, so clicking it opens or closes it instead. */
    function selectOrToggleFolder(path: string, file: FileEntry | CommitFile) {
        if (!isIgnoredFolder(path)) {
            emit('select', { path, staged: unifiedStaged(file) })
            return
        }
        if (!openIgnoredFolders.delete(path)) void loadIgnoredFolder(path)
    }

    async function run(fn: () => Promise<unknown>, ok: string | null, busyLabel = 'Working…', light = false): Promise<boolean> {
        if (pending.value) return false
        pending.value = true
        try {
            await uiTransient.withBusy(async () => {
                await fn()
                if (light && props.refreshStatus) await props.refreshStatus()
                else await props.refresh()
                await loadAllFiles()
            }, busyLabel)
            if (ok) notify(ok, 'success')
            return true
        } catch (error) {
            notify(errorMessage(error), 'error')
            return false
        } finally {
            pending.value = false
        }
    }

    /** Index/worktree-only action — a status refresh is enough, so no log/branch/remote spawns follow. */
    function runIndex(fn: () => Promise<unknown>, ok: string | null, busyLabel = 'Working…'): Promise<boolean> {
        return run(fn, ok, busyLabel, true)
    }

    /**
     * Commit, then optionally push. A failed push must not read as a failed commit: the commit already landed, so the message box is
     * cleared (a retry would only hit "nothing to commit") and the error says the push is what failed.
     */
    async function commitThenPush(
        text: string,
        push: boolean,
        repoPath?: string,
        busyLabel?: string,
        stageAllFirst = false
    ): Promise<boolean> {
        let committed = false
        const ok = await run(
            async () => {
                if (stageAllFirst) await window.api.stageAll(repoPath)
                await window.api.commitWithAmend(text, false, repoPath)
                committed = true
                if (!push) return
                try {
                    await window.api.push(false, repoPath)
                } catch (error) {
                    throw new Error(`Committed, but push failed: ${errorMessage(error)}`)
                }
            },
            null,
            busyLabel
        )
        if (committed) message.value = ''
        // run() skips its refresh when the action throws — the new commit still has to show up.
        if (committed && !ok) void props.refresh()
        return ok
    }

    async function doCommit(push = false) {
        if (!message.value.trim()) {
            notify('Enter a commit message first', 'warning')
            return
        }
        // Ctrl/Cmd+Enter reaches here without the Commit button's disabled check.
        if (staged.value.length === 0) {
            notify('Stage changes first', 'warning')
            return
        }
        const text = message.value.trim()
        const ok = await commitThenPush(text, push, undefined, push ? 'Committing and pushing…' : 'Committing…')
        if (!ok) return
        if (push) notify('Committed and pushed successfully', 'success')
        // A pushed commit already lives on the remote — local undo would desync, so no Undo offered.
        else void notifyUndoable(repoStore.repo?.path, 'Committed successfully')
    }

    const canGenerate = computed(
        () =>
            isWorkdir.value &&
            props.files.length > 0 &&
            ai.configured &&
            !pending.value &&
            !generating.value &&
            // A merge/rebase conflict has no committable state — the panel shows the
            // conflict actions instead, and the palette path shares this gate.
            !inConflictFlow.value
    )

    const showAiGroup = computed(() => ai.configured)

    async function generateMessage() {
        if (generating.value) return
        aiMenuOpen.value = false
        // Pin the repo for the whole flow: generation takes seconds (model
        // round-trip), and every follow-up step must target this repo even if
        // the user switches tabs meanwhile — never the newly activated one.
        const repoPath = repoStore.repo?.path
        if (!repoPath) {
            notify('No repository opened', 'warning')
            return
        }
        generating.value = true
        generatingRepo.value = repoPath
        try {
            const scope = ui.aiCommitMode === 'off' ? 'staged' : 'all'
            const generated = (
                await uiTransient.withBusy(
                    () => window.api.ai.generateCommitMessage(scope, repoPath),
                    'Generating commit message…'
                )
            ).trim()
            // Switched tabs mid-flight: the message describes the pinned repo, so it
            // must not land in another repo's box — and auto-commit must not run at all.
            if (repoStore.repo?.path !== repoPath) {
                notify('Repository changed during generation — message discarded', 'warning')
                return
            }
            message.value = generated
            if (generated && ui.aiCommitMode !== 'off') {
                const mode = ui.aiCommitMode
                const ok = await commitThenPush(generated, mode === 'commit-push', repoPath, undefined, true)
                if (!ok) return
                if (mode === 'commit-push') notify('Committed and pushed successfully', 'success')
                else void notifyUndoable(repoPath, 'Committed successfully')
            }
        } catch (error) {
            const msg = errorMessage(error)
            // Cancellation is intentional — a warning toast, never the error dialog.
            if (/cancel/i.test(msg)) notify('Generation cancelled', 'warning')
            else notify(msg, 'error')
        } finally {
            generating.value = false
            generatingRepo.value = null
        }
    }

    // Command palette one-shot AI run: temporarily switch the AI mode, run the existing
    // generateMessage() flow, then restore the user's own aiCommitMode setting.
    watch(
        () => ui.aiRunRequest,
        async request => {
            if (!request) return
            ui.aiRunRequest = null
            if (!canGenerate.value) {
                notify('AI commit is unavailable right now', 'warning')
                return
            }
            const previousMode = ui.aiCommitMode
            ui.aiCommitMode = request
            try {
                await generateMessage()
            } finally {
                ui.aiCommitMode = previousMode
            }
        }
    )

    const committing = computed(() => pending.value)

    function startResizeBox(event: MouseEvent) {
        event.preventDefault()
        beginPersistenceBurst()
        const startY = event.clientY
        const startH = ui.summaryHeight
        const onMove = (moveEvent: MouseEvent) => {
            ui.summaryHeight = Math.min(480, Math.max(140, startH + (startY - moveEvent.clientY)))
        }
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

    function openFileMenu(event: MouseEvent, path: string, file?: FileEntry | CommitFile) {
        const workdirFile = isWorkdir.value ? (file as FileEntry | undefined) : undefined
        const worktreeEntry = repoStore.repo?.files.find(entry => entry.path === path)
        if (ignoredSet.value.has(path)) {
            menu.value = {
                x: event.clientX,
                y: event.clientY,
                path: path.replace(/\/$/, ''),
                directory: path.endsWith('/'),
                untracked: true,
                ignored: true,
                workdir: true,
                repoPath: repoStore.repo?.path,
            }
            return
        }
        menu.value = {
            x: event.clientX,
            y: event.clientY,
            path,
            untracked: !!workdirFile && isUntracked(workdirFile),
            deleted: !isWorkdir.value && !!file && unifiedCommitFile(file).status === 'D',
            missingFromWorktree: !!worktreeEntry && (worktreeEntry.staged === 'D' || worktreeEntry.unstaged === 'D'),
            workdir: isWorkdir.value,
            repoPath: repoStore.repo?.path,
        }
    }
    function openDirectoryMenu(event: MouseEvent, path: string) {
        menu.value = {
            x: event.clientX,
            y: event.clientY,
            path,
            directory: true,
            workdir: isWorkdir.value,
            repoPath: repoStore.repo?.path,
        }
    }

    const STATUS_LABEL: Record<string, string> = {
        M: 'Modified',
        A: 'Added',
        D: 'Deleted',
        '?': 'Untracked',
        R: 'Renamed',
        C: 'Copied',
        U: 'Conflict',
    }
    function unstage(file: FileEntry) {
        void runIndex(() => window.api.unstage([file.path]), null)
    }
    function stage(file: FileEntry) {
        void runIndex(() => window.api.stage([file.path]), null)
    }
    function filesInDirectory(path: string, files: FileEntry[]) {
        const prefix = `${path}/`
        return files.filter(file => file.path.startsWith(prefix))
    }
    function stageDirectory(path: string) {
        const files = filesInDirectory(path, [...unstaged.value, ...untracked.value])
        if (files.length === 0) return
        void runIndex(() => window.api.stage(files.map(file => file.path)), null)
    }
    function unstageAll() {
        void runIndex(() => window.api.unstageAll(), null)
    }
    function unstageDirectory(path: string) {
        const files = filesInDirectory(path, staged.value)
        if (files.length === 0) return
        void runIndex(() => window.api.unstage(files.map(file => file.path)), null)
    }
    function stageAll() {
        void runIndex(() => window.api.stageAll(), null)
    }
    async function discard(file: FileEntry) {
        const untrackedFile = isUntracked(file)
        const ok = await confirmDialog({
            title: untrackedFile ? 'Delete untracked file' : 'Discard changes',
            message: untrackedFile
                ? 'This file is not in Git history, so it is gone for good.'
                : 'The file goes back to its last committed version.',
            target: { label: 'File', rows: [{ icon: 'file', path: file.path, meta: untrackedFile ? 'untracked' : 'modified' }] },
            note: 'irreversible',
            confirmLabel: untrackedFile ? 'Delete file' : 'Discard',
            tone: 'danger',
            icon: untrackedFile ? 'delete' : 'reset',
            confirmIcon: untrackedFile ? 'delete' : 'reset',
        })
        if (!ok) return
        void runIndex(
            () => window.api.discardFiles([{ path: file.path, untracked: untrackedFile }]),
            untrackedFile ? 'File deleted' : 'Changes discarded'
        )
    }
    async function discardDirectory(path: string) {
        const files = filesInDirectory(path, [...unstaged.value, ...untracked.value])
        if (files.length === 0) return
        const ok = await confirmDialog({
            title: 'Discard folder changes',
            message: 'Every unstaged change in this folder is reverted.',
            target: {
                label: 'Folder',
                rows: [{ icon: 'folder', path, meta: `${files.length} file${files.length === 1 ? '' : 's'}` }],
            },
            effects: [
                { kind: 'lost', text: 'Unstaged edits are reverted' },
                { kind: 'lost', text: 'Untracked files inside are deleted' },
            ],
            note: 'irreversible',
            confirmLabel: 'Discard',
            tone: 'danger',
            icon: 'reset',
            confirmIcon: 'reset',
        })
        if (!ok) return
        void runIndex(
            () => window.api.discardFiles(files.map(file => ({ path: file.path, untracked: isUntracked(file) }))),
            'Folder changes discarded'
        )
    }
    async function discardUnstagedAll() {
        const ok = await confirmDialog({
            title: 'Discard unstaged changes',
            message: 'Every tracked file with unstaged edits is reverted.',
            effects: [
                { kind: 'lost', text: 'Unstaged changes to tracked files are lost' },
                { kind: 'kept', text: 'Staged changes are kept' },
            ],
            note: 'irreversible',
            confirmLabel: 'Discard all',
            tone: 'danger',
            icon: 'reset',
            confirmIcon: 'reset',
        })
        if (!ok) return
        void runIndex(() => window.api.discardUnstaged(), 'Unstaged changes discarded')
    }

    function badgeClass(badge: string) {
        const status = badge === '?' ? 'A' : badge === 'R' || badge === 'C' ? 'M' : badge
        return `b-${status.toLowerCase()}`
    }
    function badgeText(badge: string) {
        return badge === '?' ? 'A' : badge
    }

    function hasStatus(status: string) {
        return status !== '' && status !== ' '
    }
    function unifiedWorkdirFile(file: FileEntry | CommitFile) {
        return file as FileEntry
    }
    function unifiedCommitFile(file: FileEntry | CommitFile) {
        return file as CommitFile
    }
    function unifiedStatus(file: FileEntry | CommitFile) {
        if (!isWorkdir.value) return unifiedCommitFile(file).status
        const workdirFile = unifiedWorkdirFile(file)
        if (isUntracked(workdirFile)) return '?'
        return hasStatus(workdirFile.staged) ? workdirFile.staged : hasStatus(workdirFile.unstaged) ? workdirFile.unstaged : ''
    }
    function unifiedStaged(file: FileEntry | CommitFile) {
        return isWorkdir.value && !isUntracked(unifiedWorkdirFile(file)) && hasStatus(unifiedWorkdirFile(file).staged)
    }
    function unifiedUnstaged(file: FileEntry | CommitFile) {
        return isWorkdir.value && hasStatus(unifiedWorkdirFile(file).unstaged)
    }
    const soloFileSet = computed(() => new Set(repoStore.soloFiles ?? []))
    /**
     * Focus mode: while a branch is soloed, fade tracked workdir files its visible commits never touched. New files (untracked /
     * staged-added) are current work and always stay bright.
     */
    function dimmedBySolo(file: FileEntry | CommitFile): boolean {
        if (!isWorkdir.value || !repoStore.soloBranch || !repoStore.soloFiles?.length) return false
        const workdirFile = file as FileEntry
        if (workdirFile.unstaged === '?' || workdirFile.staged === 'A') return false
        return !soloFileSet.value.has(workdirFile.path)
    }

    const firstLine = computed(() => message.value.split('\n')[0] ?? '')
    const subjectCountClass = computed(() => (firstLine.value.length > 72 ? 'over' : firstLine.value.length > 50 ? 'warn' : ''))
</script>

<template>
    <div
        class="file-panel"
        role="region"
        aria-label="Changes"
        :class="{ 'commit-mode': isDetails }">
        <div
            class="panel-heading"
            :class="{ 'commit-mode': isDetails }">
            <div class="panel-heading-title">
                <i-icon-park-outline-change
                    v-if="isDetails"
                    width="16"
                    height="16" />
                <i-lucide-file-diff
                    v-else
                    width="16"
                    height="16" /><strong>{{ isDetails ? (mode === 'stash' ? 'Stash Changes' : 'Committed History') : 'Changes' }}</strong>
            </div>
            <div class="panel-heading-side">
                <div class="file-view-controls">
                    <button
                        class="file-mode-btn"
                        :title="ui.fileViewMode === 'tree' ? 'Show as flat list' : 'Show as tree'"
                        @click="toggleViewMode()">
                        <i-lucide-list
                            v-if="ui.fileViewMode === 'tree'"
                            width="15"
                            height="15" />
                        <i-lucide-folder-tree
                            v-else
                            width="15"
                            height="15" />
                    </button>
                    <span class="file-controls-divider" />
                    <button
                        class="file-mode-btn file-scope-btn"
                        :class="{ active: ui.fileFilterMode === 'all' }"
                        :title="ui.fileFilterMode === 'all' ? 'Show changed files' : 'View all files'"
                        :aria-label="ui.fileFilterMode === 'all' ? 'Show changed files' : 'View all files'"
                        @click="ui.fileFilterMode = ui.fileFilterMode === 'all' ? 'changed' : 'all'">
                        <i-lucide-list-tree
                            width="15"
                            height="15" />
                    </button>
                    <template v-if="mode === 'workdir'">
                        <span class="file-controls-divider" />
                        <button
                            class="file-mode-btn file-ignored-btn"
                            :class="{ active: showIgnored }"
                            :title="showIgnored ? 'Hide ignored files' : 'Show ignored files'"
                            :aria-label="showIgnored ? 'Hide ignored files' : 'Show ignored files'"
                            @click="showIgnored = !showIgnored">
                            <ThinkSpinner
                                v-if="loadingIgnored"
                                compact />
                            <i-lucide-eye
                                v-else-if="showIgnored"
                                width="15"
                                height="15" />
                            <i-lucide-eye-off
                                v-else
                                width="15"
                                height="15" />
                        </button>
                        <span class="file-controls-divider" />
                        <button
                            class="file-mode-btn refresh-btn"
                            title="Refresh changes"
                            :disabled="pending"
                            @click="refreshPanel()">
                            <ThinkSpinner
                                v-if="pending"
                                compact />
                            <i-lucide-refresh-cw
                                v-else
                                width="15"
                                height="15" />
                        </button>
                    </template>
                    <template v-if="isDetails">
                        <span class="file-controls-divider" />
                        <button
                            class="commit-close-btn file-mode-btn"
                            title="Close details (show working directory)"
                            @click="emit('close-commit')">
                            <CloseXIcon />
                        </button>
                    </template>
                </div>
            </div>
        </div>

        <div
            ref="fileGroups"
            class="file-groups"
            tabindex="0"
            @scroll.passive="onFileGroupsScroll"
            role="listbox"
            aria-label="Files"
            @keydown="onFileListKeydown">
            <div
                v-if="loading"
                class="diff-loading">
                <div class="busy-card">
                    <ThinkSpinner suffix="Loading files…" />
                </div>
            </div>
            <template v-else-if="ui.fileFilterMode === 'all'">
                <div class="group-header">
                    <h4
                        :class="{ 'can-toggle': canToggleAll(allDirPaths) }"
                        @click="canToggleAll(allDirPaths) && toggleAllDirs('all', allDirPaths)">
                        <CollapseAllButton
                            v-if="canToggleAll(allDirPaths)"
                            :all-collapsed="allDirsCollapsed('all', allDirPaths)"
                            @toggle="toggleAllDirs('all', allDirPaths)" />
                        All files <span>{{ allFiles.length }}</span>
                    </h4>
                </div>
                <div
                    :ref="el => setGroupStart('all', el)"
                    aria-hidden="true"
                    :style="{ height: `${allView.padTop}px` }" />
                <template
                    v-for="row in allView.rows"
                    :key="row.key">
                    <div
                        v-if="row.kind === 'dir'"
                        class="dir-row"
                        tabindex="-1"
                        role="option"
                        :aria-expanded="!isDirCollapsed('all', row.fullPath)"
                        :style="{ paddingLeft: `${12 + row.depth * 14}px` }"
                        @click="toggleDir('all', row.fullPath)"
                        @contextmenu.prevent="openDirectoryMenu($event, row.fullPath)">
                        <i-lucide-chevron-right
                            v-if="isDirCollapsed('all', row.fullPath)"
                            class="dir-chevron"
                            width="13"
                            height="13" />
                        <i-lucide-chevron-down
                            v-else
                            class="dir-chevron"
                            width="13"
                            height="13" />
                        <i-codicon-folder
                            class="dir-icon"
                            width="14"
                            height="14" />
                        <span class="dir-label">
                            <span
                                class="file-path dir-name"
                                :title="row.fullPath"
                                >{{ row.name }}</span
                            >
                            <span class="dir-count">{{ row.count }}</span>
                        </span>
                    </div>
                    <div
                        v-else
                        class="file-row"
                        tabindex="-1"
                        role="option"
                        :aria-selected="selected?.path === row.fullPath"
                        :aria-expanded="isIgnoredFolder(row.fullPath) ? openIgnoredFolders.has(row.fullPath) : undefined"
                        :class="{
                            selected: selected?.path === row.fullPath,
                            'file-dimmed': ignoredSet.has(row.fullPath) || dimmedBySolo(row.file!),
                        }"
                        :style="{ paddingLeft: `${12 + row.depth * 14}px` }"
                        @click="selectOrToggleFolder(row.fullPath, row.file!)"
                        @contextmenu.prevent="openFileMenu($event, row.fullPath, row.file!)">
                        <span
                            v-if="unifiedStatus(row.file!)"
                            class="badge"
                            :class="badgeClass(unifiedStatus(row.file!))"
                            >{{ badgeText(unifiedStatus(row.file!)) }}</span
                        >
                        <template v-else-if="isIgnoredFolder(row.fullPath)">
                            <i-lucide-chevron-down
                                v-if="openIgnoredFolders.has(row.fullPath)"
                                class="dir-chevron"
                                width="13"
                                height="13" />
                            <i-lucide-chevron-right
                                v-else
                                class="dir-chevron"
                                width="13"
                                height="13" />
                            <i-codicon-folder
                                class="dir-icon"
                                width="14"
                                height="14" />
                        </template>
                        <span
                            v-else
                            class="file-status-spacer" />
                        <span
                            class="file-path"
                            :class="{ 'file-deleted': unifiedStatus(row.file!) === 'D' }"
                            :title="row.fullPath"
                            >{{ row.name }}</span
                        >
                        <template v-if="isWorkdir">
                            <div
                                v-if="isConflicted(unifiedWorkdirFile(row.file!))"
                                class="conflict-row-actions">
                                <button
                                    class="detail-action accent"
                                    title="Mark this file as resolved (for files fixed outside the app)"
                                    @click.stop="markResolved(unifiedWorkdirFile(row.file!))">
                                    <i-lucide-check
                                        width="12"
                                        height="12" />
                                    Resolve
                                </button>
                            </div>
                            <template v-else>
                                <button
                                    v-if="unifiedStaged(row.file!)"
                                    class="icon-btn"
                                    title="Unstage"
                                    @click.stop="unstage(unifiedWorkdirFile(row.file!))">
                                    <i-lucide-minus
                                        width="14"
                                        height="14" />
                                </button>
                                <button
                                    v-if="unifiedUnstaged(row.file!) || isUntracked(unifiedWorkdirFile(row.file!))"
                                    class="icon-btn"
                                    title="Stage"
                                    @click.stop="stage(unifiedWorkdirFile(row.file!))">
                                    <i-lucide-plus
                                        width="14"
                                        height="14" />
                                </button>
                                <button
                                    v-if="unifiedUnstaged(row.file!) || isUntracked(unifiedWorkdirFile(row.file!))"
                                    class="icon-btn danger"
                                    title="Discard changes"
                                    @click.stop="discard(unifiedWorkdirFile(row.file!))">
                                    <i-lucide-rotate-ccw
                                        width="13"
                                        height="13" />
                                </button>
                            </template>
                        </template>
                        <span
                            v-else-if="unifiedCommitFile(row.file!).additions || unifiedCommitFile(row.file!).deletions"
                            class="commit-file-stats">
                            <span
                                v-if="unifiedCommitFile(row.file!).additions"
                                class="stat-add"
                                >+{{ unifiedCommitFile(row.file!).additions.toLocaleString() }}</span
                            >
                            <span
                                v-if="unifiedCommitFile(row.file!).deletions"
                                class="stat-del"
                                >−{{ unifiedCommitFile(row.file!).deletions.toLocaleString() }}</span
                            >
                        </span>
                    </div>
                </template>
                <div
                    aria-hidden="true"
                    :style="{ height: `${allView.padBottom}px` }" />
                <div
                    v-if="allRows.length === 0"
                    class="group-empty">
                    No files
                </div>
            </template>

            <template v-else-if="mode === 'workdir'">
                <template v-if="conflictedFiles.length > 0">
                    <div class="group-header">
                        <h4>Conflicted files <span>{{ conflictedFiles.length }}</span></h4>
                        <div class="group-header-actions">
                            <button
                                class="link-btn warn"
                                title="Mark every remaining conflicted file as resolved (for files fixed outside the app)"
                                @click="markAllResolved()">
                                Mark all resolved
                            </button>
                        </div>
                    </div>
                    <div
                        v-for="file in conflictedFiles"
                        :key="file.path"
                        class="file-row"
                        tabindex="-1"
                        role="option"
                        :aria-selected="selected?.path === file.path"
                        :class="{ selected: selected?.path === file.path }"
                        :title="`${file.path} — click to resolve conflicts`"
                        @click="emit('select', { path: file.path, staged: true })"
                        @contextmenu.prevent="openFileMenu($event, file.path, file)">
                        <span class="badge b-u">U</span>
                        <span
                            class="file-path"
                            :title="`${file.path} — Conflict`"
                            >{{ file.path }}</span
                        >
                        <div class="conflict-row-actions">
                            <button
                                class="detail-action accent"
                                title="Mark this file as resolved (for files fixed outside the app)"
                                @click.stop="markResolved(file)">
                                <i-lucide-check
                                    width="12"
                                    height="12" />
                                Resolve
                            </button>
                        </div>
                    </div>
                </template>

                <template v-if="staged.length > 0">
                    <div class="group-header">
                        <h4
                            :class="{ 'can-toggle': canToggleAll(stagedDirPaths) }"
                            @click="canToggleAll(stagedDirPaths) && toggleAllDirs('staged', stagedDirPaths)">
                            <CollapseAllButton
                                v-if="canToggleAll(stagedDirPaths)"
                                :all-collapsed="allDirsCollapsed('staged', stagedDirPaths)"
                                @toggle="toggleAllDirs('staged', stagedDirPaths)" />
                            {{ isMerging ? 'Resolved files' : 'Staged files' }} <span>{{ staged.length }}</span>
                        </h4>
                        <div class="group-header-actions">
                            <button
                                class="link-btn warn"
                                @click="unstageAll()">
                                Unstage all
                            </button>
                        </div>
                    </div>
                    <div
                        :ref="el => setGroupStart('staged', el)"
                        aria-hidden="true"
                        :style="{ height: `${stagedView.padTop}px` }" />
                    <template
                        v-for="row in stagedView.rows"
                        :key="row.key">
                        <div
                            v-if="row.kind === 'dir'"
                            class="dir-row"
                            tabindex="-1"
                            role="option"
                            :aria-expanded="!isDirCollapsed('staged', row.fullPath)"
                            :style="{ paddingLeft: `${12 + row.depth * 14}px` }"
                            @click="toggleDir('staged', row.fullPath)"
                            @contextmenu.prevent="openDirectoryMenu($event, row.fullPath)">
                            <i-lucide-chevron-right
                                v-if="isDirCollapsed('staged', row.fullPath)"
                                class="dir-chevron"
                                width="13"
                                height="13" />
                            <i-lucide-chevron-down
                                v-else
                                class="dir-chevron"
                                width="13"
                                height="13" />
                            <i-codicon-folder
                                class="dir-icon"
                                width="14"
                                height="14" />
                            <span class="dir-label">
                                <span
                                    class="file-path dir-name"
                                    :title="row.fullPath"
                                    >{{ row.name }}</span
                                >
                                <span class="dir-count">{{ row.count }}</span>
                            </span>
                            <div class="dir-actions">
                                <button
                                    class="icon-btn"
                                    :disabled="pending"
                                    title="Unstage all files in this folder"
                                    @click.stop="unstageDirectory(row.fullPath)">
                                    <i-lucide-minus
                                        width="14"
                                        height="14" />
                                </button>
                            </div>
                        </div>
                        <div
                            v-else
                            class="file-row"
                            tabindex="-1"
                            role="option"
                            :aria-selected="selected?.path === row.fullPath"
                            :class="{
                                selected: selected?.path === row.fullPath && selected.staged,
                                'file-dimmed': dimmedBySolo(row.file!),
                            }"
                            :style="{ paddingLeft: `${12 + row.depth * 14}px` }"
                            @click="emit('select', { path: row.fullPath, staged: true })"
                            @contextmenu.prevent="openFileMenu($event, row.fullPath, row.file!)">
                            <span
                                class="badge"
                                :class="badgeClass(row.file!.staged)"
                                >{{ row.file!.staged }}</span
                            >
                            <span
                                class="file-path"
                                :class="{ 'file-deleted': row.file!.staged === 'D' }"
                                :title="`${row.fullPath} — ${STATUS_LABEL[row.file!.staged] ?? ''}`"
                                >{{ row.name }}</span
                            >
                            <button
                                class="icon-btn"
                                title="Unstage"
                                @click.stop="unstage(row.file!)">
                                <i-lucide-minus
                                    width="14"
                                    height="14" />
                            </button>
                        </div>
                    </template>
                    <div
                        aria-hidden="true"
                        :style="{ height: `${stagedView.padBottom}px` }" />
                </template>

                <div class="group-header">
                    <h4
                        :class="{ 'can-toggle': canToggleAll(unstagedDirPaths) }"
                        @click="canToggleAll(unstagedDirPaths) && toggleAllDirs('unstaged', unstagedDirPaths)">
                        <CollapseAllButton
                            v-if="canToggleAll(unstagedDirPaths)"
                            :all-collapsed="allDirsCollapsed('unstaged', unstagedDirPaths)"
                            @toggle="toggleAllDirs('unstaged', unstagedDirPaths)" />
                        Unstaged <span>{{ unstaged.length + untracked.length }}</span>
                    </h4>
                    <div class="group-header-actions">
                        <button
                            v-if="unstaged.length > 0"
                            class="link-btn danger"
                            title="Discard all unstaged changes (staged changes are kept)"
                            @click="discardUnstagedAll()">
                            Discard all
                        </button>
                        <button
                            v-if="unstaged.length > 0 || untracked.length > 0"
                            class="link-btn good"
                            title="Stage all changes (including untracked files)"
                            @click="stageAll()">
                            Stage all
                        </button>
                    </div>
                </div>
                <div
                    :ref="el => setGroupStart('unstaged', el)"
                    aria-hidden="true"
                    :style="{ height: `${unstagedView.padTop}px` }" />
                <template
                    v-for="row in unstagedView.rows"
                    :key="row.key">
                    <div
                        v-if="row.kind === 'dir'"
                        class="dir-row"
                        tabindex="-1"
                        role="option"
                        :aria-expanded="!isDirCollapsed('unstaged', row.fullPath)"
                        :style="{ paddingLeft: `${12 + row.depth * 14}px` }"
                        @click="toggleDir('unstaged', row.fullPath)"
                        @contextmenu.prevent="openDirectoryMenu($event, row.fullPath)">
                        <i-lucide-chevron-right
                            v-if="isDirCollapsed('unstaged', row.fullPath)"
                            class="dir-chevron"
                            width="13"
                            height="13" />
                        <i-lucide-chevron-down
                            v-else
                            class="dir-chevron"
                            width="13"
                            height="13" />
                        <i-codicon-folder
                            class="dir-icon"
                            width="14"
                            height="14" />
                        <span class="dir-label">
                            <span
                                class="file-path dir-name"
                                :title="row.fullPath"
                                >{{ row.name }}</span
                            >
                            <span class="dir-count">{{ row.count }}</span>
                        </span>
                        <div class="dir-actions">
                            <button
                                class="icon-btn"
                                :disabled="pending"
                                title="Stage all files in this folder"
                                @click.stop="stageDirectory(row.fullPath)">
                                <i-lucide-plus
                                    width="14"
                                    height="14" />
                            </button>
                            <button
                                class="icon-btn danger"
                                :disabled="pending"
                                title="Discard all changes in this folder"
                                @click.stop="discardDirectory(row.fullPath)">
                                <i-lucide-rotate-ccw
                                    width="13"
                                    height="13" />
                            </button>
                        </div>
                    </div>
                    <div
                        v-else
                        class="file-row"
                        tabindex="-1"
                        role="option"
                        :aria-selected="selected?.path === row.fullPath"
                        :class="{
                            selected: selected?.path === row.fullPath && !selected.staged,
                            'file-dimmed': dimmedBySolo(row.file!),
                        }"
                        :style="{ paddingLeft: `${12 + row.depth * 14}px` }"
                        @click="emit('select', { path: row.fullPath, staged: false })"
                        @contextmenu.prevent="openFileMenu($event, row.fullPath, row.file!)">
                        <span
                            class="badge"
                            :class="badgeClass(row.file!.unstaged)"
                            >{{ badgeText(row.file!.unstaged) }}</span
                        >
                        <span
                            class="file-path"
                            :class="{ 'file-deleted': row.file!.unstaged === 'D' }"
                            :title="`${row.fullPath} — ${STATUS_LABEL[row.file!.unstaged] ?? ''}`"
                            >{{ row.name }}</span
                        >
                        <button
                            class="icon-btn"
                            title="Stage"
                            @click.stop="stage(row.file!)">
                            <i-lucide-plus
                                width="14"
                                height="14" />
                        </button>
                        <button
                            class="icon-btn danger"
                            :title="isUntracked(row.file!) ? 'Discard (deletes the file)' : 'Discard changes'"
                            @click.stop="discard(row.file!)">
                            <i-lucide-rotate-ccw
                                width="13"
                                height="13" />
                        </button>
                    </div>
                </template>
                <div
                    aria-hidden="true"
                    :style="{ height: `${unstagedView.padBottom}px` }" />
                <div
                    v-if="unstaged.length === 0 && untracked.length === 0"
                    class="group-empty">
                    {{ files.length === 0 ? 'Working tree clean' : 'No unstaged changes' }}
                </div>
            </template>

            <template v-else>
                <div class="group-header">
                    <h4
                        :class="{ 'can-toggle': canToggleAll(commitDirPaths) }"
                        @click="canToggleAll(commitDirPaths) && toggleAllDirs('commit', commitDirPaths)">
                        <CollapseAllButton
                            v-if="canToggleAll(commitDirPaths)"
                            :all-collapsed="allDirsCollapsed('commit', commitDirPaths)"
                            @toggle="toggleAllDirs('commit', commitDirPaths)" />
                        Changed files <span>{{ commitFileList.length }}</span>
                    </h4>
                    <span
                        v-if="commitTotals && (commitTotals.additions || commitTotals.deletions)"
                        class="commit-file-stats">
                        <span
                            v-if="commitTotals.additions"
                            class="stat-add"
                            >+{{ commitTotals.additions.toLocaleString() }}</span
                        >
                        <span
                            v-if="commitTotals.deletions"
                            class="stat-del"
                            >−{{ commitTotals.deletions.toLocaleString() }}</span
                        >
                    </span>
                </div>
                <div
                    :ref="el => setGroupStart('commit', el)"
                    aria-hidden="true"
                    :style="{ height: `${commitView.padTop}px` }" />
                <template
                    v-for="row in commitView.rows"
                    :key="row.key">
                    <div
                        v-if="row.kind === 'dir'"
                        class="dir-row"
                        tabindex="-1"
                        role="option"
                        :aria-expanded="!isDirCollapsed('commit', row.fullPath)"
                        :style="{ paddingLeft: `${12 + row.depth * 14}px` }"
                        @click="toggleDir('commit', row.fullPath)"
                        @contextmenu.prevent="openDirectoryMenu($event, row.fullPath)">
                        <i-lucide-chevron-right
                            v-if="isDirCollapsed('commit', row.fullPath)"
                            class="dir-chevron"
                            width="13"
                            height="13" />
                        <i-lucide-chevron-down
                            v-else
                            class="dir-chevron"
                            width="13"
                            height="13" />
                        <i-codicon-folder
                            class="dir-icon"
                            width="14"
                            height="14" />
                        <span class="dir-label">
                            <span
                                class="file-path dir-name"
                                :title="row.fullPath"
                                >{{ row.name }}</span
                            >
                            <span class="dir-count">{{ row.count }}</span>
                        </span>
                    </div>
                    <div
                        v-else
                        class="commit-file-block">
                        <div
                            class="file-row"
                            tabindex="-1"
                            role="option"
                            :aria-selected="selected?.path === row.fullPath"
                            :class="{ selected: selected?.path === row.fullPath }"
                            :style="{ paddingLeft: `${12 + row.depth * 14}px` }"
                            @click="emit('select', { path: row.fullPath, staged: false })"
                            @contextmenu.prevent="openFileMenu($event, row.fullPath, row.file!)">
                            <span
                                class="badge"
                                :class="badgeClass(row.file!.status)"
                                >{{ row.file!.status }}</span
                            >
                            <span
                                class="file-path"
                                :class="{ 'file-deleted': row.file!.status === 'D' }"
                                :title="row.fullPath"
                                >{{ row.name }}</span
                            >
                            <span class="commit-file-stats">
                                <span
                                    v-if="row.file!.additions"
                                    class="stat-add"
                                    >+{{ row.file!.additions.toLocaleString() }}</span
                                >
                                <span
                                    v-if="row.file!.deletions"
                                    class="stat-del"
                                    >−{{ row.file!.deletions.toLocaleString() }}</span
                                >
                            </span>
                        </div>
                    </div>
                </template>
                <div
                    aria-hidden="true"
                    :style="{ height: `${commitView.padBottom}px` }" />
                <div
                    v-if="commitFileList.length === 0"
                    class="group-empty">
                    No changed files
                </div>
            </template>

            <FileContextMenu
                :menu="menu"
                :refresh="refreshPanel"
                @close="menu = null"
                @show-history="path => emit('show-history', path)"
                @show-blame="path => emit('show-blame', path)"
                @show-preview="path => emit('show-preview', path)" />
        </div>

        <div class="to-top-anchor">
            <button
                v-if="showToTop"
                class="to-top-btn"
                title="Back to top"
                aria-label="Back to top"
                @click="scrollToTop">
                <ToTopIcon />
            </button>
        </div>

        <div
            v-if="showIgnored && !loading && mode === 'workdir' && ui.fileFilterMode !== 'all'"
            class="ignored-box"
            :style="{ height: `${ui.ignoredHeight}px` }">
            <div
                class="ignored-resize-handle"
                title="Drag to resize · double-click to reset"
                @mousedown="startResizeIgnored"
                @dblclick="ui.ignoredHeight = IGNORED_DEFAULT_HEIGHT" />
            <div class="group-header">
                <h4
                    :class="{ 'can-toggle': canToggleAll(ignoredDirPaths) }"
                    @click="canToggleAll(ignoredDirPaths) && toggleAllDirs('ignored', ignoredDirPaths)">
                    <CollapseAllButton
                        v-if="canToggleAll(ignoredDirPaths)"
                        :all-collapsed="allDirsCollapsed('ignored', ignoredDirPaths)"
                        @toggle="toggleAllDirs('ignored', ignoredDirPaths)" />
                    Ignored <span v-if="!loadingIgnored">{{ ignoredFiles.length }}</span>
                </h4>
            </div>
            <div
                ref="ignoredList"
                class="ignored-list"
                tabindex="0"
                role="listbox"
                aria-label="Ignored files"
                @scroll.passive="syncFileScroll"
                @keydown="onFileListKeydown">
                <div
                    :ref="el => setGroupStart('ignored', el)"
                    aria-hidden="true"
                    :style="{ height: `${ignoredView.padTop}px` }" />
                <template
                    v-for="row in ignoredView.rows"
                    :key="row.key">
                    <div
                        v-if="row.kind === 'dir'"
                        class="dir-row"
                        tabindex="-1"
                        role="option"
                        :aria-expanded="!isDirCollapsed('ignored', row.fullPath)"
                        :style="{ paddingLeft: `${12 + row.depth * 14}px` }"
                        @click="toggleDir('ignored', row.fullPath)"
                        @contextmenu.prevent="openDirectoryMenu($event, row.fullPath)">
                        <i-lucide-chevron-right
                            v-if="isDirCollapsed('ignored', row.fullPath)"
                            class="dir-chevron"
                            width="13"
                            height="13" />
                        <i-lucide-chevron-down
                            v-else
                            class="dir-chevron"
                            width="13"
                            height="13" />
                        <i-codicon-folder
                            class="dir-icon"
                            width="14"
                            height="14" />
                        <span class="dir-label">
                            <span
                                class="file-path dir-name"
                                :title="row.fullPath"
                                >{{ row.name }}</span
                            >
                            <span class="dir-count">{{ row.count }}</span>
                        </span>
                    </div>
                    <div
                        v-else
                        class="file-row file-dimmed"
                        tabindex="-1"
                        role="option"
                        :aria-selected="selected?.path === row.fullPath"
                        :aria-expanded="isIgnoredFolder(row.fullPath) ? openIgnoredFolders.has(row.fullPath) : undefined"
                        :class="{ selected: selected?.path === row.fullPath }"
                        :style="{ paddingLeft: `${12 + row.depth * 14}px` }"
                        @click="selectOrToggleFolder(row.fullPath, row.file!)"
                        @contextmenu.prevent="openFileMenu($event, row.fullPath, row.file!)">
                        <template v-if="isIgnoredFolder(row.fullPath)">
                            <i-lucide-chevron-down
                                v-if="openIgnoredFolders.has(row.fullPath)"
                                class="dir-chevron"
                                width="13"
                                height="13" />
                            <i-lucide-chevron-right
                                v-else
                                class="dir-chevron"
                                width="13"
                                height="13" />
                            <i-codicon-folder
                                class="dir-icon"
                                width="14"
                                height="14" />
                        </template>
                        <span
                            v-else
                            class="file-status-spacer" />
                        <span
                            class="file-path"
                            :title="row.fullPath"
                            >{{ row.name }}</span
                        >
                    </div>
                </template>
                <div
                    aria-hidden="true"
                    :style="{ height: `${ignoredView.padBottom}px` }" />
                <div
                    v-if="loadingIgnored"
                    class="group-empty">
                    <ThinkSpinner suffix="Loading ignored files…" />
                </div>
                <div
                    v-else-if="ignoredFiles.length === 0"
                    class="group-empty">
                    No ignored files
                </div>
            </div>
        </div>

        <div class="commit-box">
            <div
                v-if="isWorkdir && inConflictFlow"
                class="merge-actions">
                <button
                    class="btn conflict-continue"
                    :disabled="conflictedFiles.length > 0 || pending"
                    :title="conflictedFiles.length ? 'Resolve all conflicts first' : ''"
                    @click="continueFlow()">
                    <ThinkSpinner
                        v-if="pending"
                        compact />
                    <i-lucide-check
                        v-else
                        width="14"
                        height="14" />
                    <span class="conflict-label">{{ pending ? continueBusyLabel : continueIdleLabel }}</span>
                </button>
                <button
                    class="btn conflict-abort"
                    :disabled="pending"
                    @click="abortFlow()">
                    <i-lucide-x
                        width="14"
                        height="14" />
                    <span class="conflict-label">{{ abortLabel }}</span>
                </button>
            </div>
            <template v-if="!inConflictFlow || (isRebasing && conflictedFiles.length === 0)">
                <div
                    class="cb-resize-handle"
                    title="Drag to resize"
                    @mousedown="startResizeBox" />
                <div
                    v-if="mode === 'workdir'"
                    class="cb-toolbar">
                    <span class="commit-box-label">
                        <i-mage-message-dots
                            width="12"
                            height="12" />
                        Message
                    </span>
                    <span
                        v-if="message"
                        :class="['subject-count', subjectCountClass]"
                        title="Title length (first line)">
                        {{ firstLine.length }} / 72
                    </span>
                </div>
                <div
                    v-if="isDetails && (commitAuthor || commitDate)"
                    class="readonly-meta-row">
                    <span class="readonly-meta readonly-meta-start">
                        {{ [commitAuthor, commitDateText].filter(Boolean).join(' · ') }}
                    </span>
                    <button
                        v-if="commitHash"
                        class="readonly-meta readonly-meta-end"
                        type="button"
                        title="Copy commit hash"
                        @click="copyHash">
                        <i-lucide-copy
                            width="10"
                            height="10" />
                        {{ commitHash.slice(0, 7) }}
                    </button>
                </div>
                <textarea
                    v-if="isDetails"
                    :value="commitMessage"
                    :style="{ height: `${ui.summaryHeight}px` }"
                    placeholder="No commit message"
                    readonly />
                <textarea
                    v-else
                    v-model="message"
                    :style="{ height: `${ui.summaryHeight}px` }"
                    placeholder="Summary of changes"
                    @keydown.enter.meta.prevent="doCommit()"
                    @keydown.enter.ctrl.prevent="doCommit()" />
                <div
                    v-if="mode === 'workdir' && showAiGroup"
                    class="summary-counter">
                    <span
                        v-if="showAiGroup"
                        class="counter-model"
                        :title="`Commit-message model: ${commitModelLabel}`">
                        <span class="counter-model-main">
                            <i-streamline-flex-color-artificial-intelligence-brain-chip-flat
                                width="12"
                                height="12"
                                class="counter-model-ic" />
                            <span class="counter-model-name">{{ commitModelShortName }}</span>
                        </span>
                        <span
                            v-if="ui.aiCommitMode !== 'off'"
                            class="counter-mode-inline">
                            <span
                                class="mode-dot"
                                :class="`cb-ai-mode-${ui.aiCommitMode}`" />
                            <span
                                class="counter-mode-label"
                                :class="`cb-ai-mode-${ui.aiCommitMode}`"
                                >{{ aiModeLabel(ui.aiCommitMode) }}</span
                            >
                        </span>
                    </span>
                </div>
                <div
                    v-if="mode === 'workdir'"
                    class="commit-actions">
                    <div class="commit-group">
                        <button
                            class="btn primary commit-btn"
                            :disabled="pending || !message.trim() || staged.length === 0"
                            title="Commit staged changes"
                            @click="doCommit(false)">
                            <ThinkSpinner
                                v-if="committing"
                                compact />
                            <i-lucide-check
                                v-else
                                width="14"
                                height="14" />
                            {{ committing ? 'Committing…' : 'Commit' }}
                        </button>
                        <span class="tab-actions-sep" />
                        <button
                            class="btn commit-push-btn"
                            :disabled="pending || !message.trim() || staged.length === 0"
                            title="Commit staged changes and push to remote"
                            @click="doCommit(true)">
                            <ThinkSpinner
                                v-if="committing"
                                compact />
                            <i-lucide-arrow-up
                                v-else
                                width="14"
                                height="14" />
                            {{ committing ? 'Committing…' : 'Commit & Push' }}
                        </button>
                        <button
                            v-if="isRebasing && conflictedFiles.length === 0"
                            class="btn"
                            :disabled="pending || !message.trim()"
                            title="Amend the commit the rebase stopped on"
                            @click="amendStoppedCommit()">
                            <i-lucide-rotate-ccw
                                width="14"
                                height="14" />
                            Amend
                        </button>
                    </div>
                    <div
                        v-if="showAiGroup"
                        ref="aiMenuRoot"
                        class="cb-ai-group cb-group-item"
                        :class="[
                            `cb-ai-mode-${ui.aiCommitMode}`,
                            { 'cb-ai-open': aiMenuOpen, 'cb-ai-disabled': !canGenerate && !generating },
                        ]">
                        <button
                            class="btn small cb-ai-btn"
                            :disabled="!canGenerate && !generating"
                            :title="
                                generating
                                    ? 'Cancel generation'
                                    : ui.aiCommitMode === 'commit-push'
                                      ? 'Generate a commit message, commit and push'
                                      : ui.aiCommitMode === 'commit'
                                        ? 'Generate a commit message and commit automatically'
                                        : 'Generate a commit message from the current changes'
                            "
                            @click="generating ? cancelGenerate() : generateMessage()">
                            <ThinkSpinner
                                v-if="generating"
                                compact />
                            <i-fluent-emoji-flat-robot
                                v-else
                                width="18"
                                height="18" />
                        </button>
                        <button
                            class="cb-ai-caret"
                            title="Choose auto-commit behavior"
                            aria-haspopup="listbox"
                            :aria-expanded="aiMenuOpen"
                            @click.stop="aiMenuOpen = !aiMenuOpen">
                            <i-lucide-chevron-down
                                width="12"
                                height="12" />
                        </button>
                        <div
                            v-if="aiMenuOpen"
                            class="cb-ai-menu"
                            :class="`cb-ai-mode-${ui.aiCommitMode}`"
                            :style="aiMenuStyle"
                            role="listbox"
                            aria-label="AI auto-commit behavior">
                            <button
                                v-for="option in AI_MODE_OPTIONS"
                                :key="option.value"
                                class="cb-ai-menu-item"
                                :class="{ active: ui.aiCommitMode === option.value }"
                                role="option"
                                :aria-selected="ui.aiCommitMode === option.value"
                                @click="selectAiMode(option.value)">
                                <i-lucide-check
                                    v-if="ui.aiCommitMode === option.value"
                                    width="13"
                                    height="13" />
                                <span
                                    v-else
                                    class="cb-ai-menu-bullet" />
                                {{ option.label }}
                            </button>
                        </div>
                    </div>
                </div>
            </template>
        </div>
    </div>
</template>
