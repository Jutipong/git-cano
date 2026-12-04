<script setup lang="ts">
    import { errorMessage } from '@shared/errors'
    import { storeToRefs } from 'pinia'
    import { nextTick, computed, inject, onBeforeUnmount, onMounted, ref, shallowRef, watch, type FunctionalComponent } from 'vue'
    import Rider from '~icons/devicon/rider'
    import VisualStudioCode from '~icons/devicon/vscode'
    import ILucideArrowDown from '~icons/lucide/arrow-down'
    import ILucideArrowUp from '~icons/lucide/arrow-up'
    import ILucideColumns2 from '~icons/lucide/columns2'
    import ILucideCopy from '~icons/lucide/copy'
    import ILucideEye from '~icons/lucide/eye'
    import ILucideGitCompareArrows from '~icons/lucide/git-compare-arrows'
    import ILucideGlobe from '~icons/lucide/globe'
    import ILucideHeading from '~icons/lucide/heading'
    import ILucideHistory from '~icons/lucide/history'
    import ILucideMaximize from '~icons/lucide/maximize'
    import ILucideMinimize from '~icons/lucide/minimize'
    import ILucideRows3 from '~icons/lucide/rows3'
    import ILucideSearch from '~icons/lucide/search'
    import ILucideSpace from '~icons/lucide/space'
    import ILucideUnfoldVertical from '~icons/lucide/unfold-vertical'
    import ILucideWrapText from '~icons/lucide/wrap-text'
    import NotepadPlusPlus from '~icons/selfhst/notepad-plus-plus'
    import Kiro from '~icons/thesvg-color/kiro'
    import WithiconsFileText from '~icons/withicons-suite/file-text'

    import { useRepoStore } from '../stores/repo'
    import { useUiStore } from '../stores/ui'
    import { useUiTransientStore, type ToastKind } from '../stores/uiTransient'
    import {
        buildComparePlan,
        buildSplitPlan,
        compareRowAt,
        compareSideOffset,
        splitRowAt,
        type ComparePlan,
        type CompareRow,
        type CompareSide,
        type SideBySideRow,
        type SplitPlan,
    } from '../utils/diffPlan'
    import { formatDatePattern } from '../utils/format'
    import {
        markChangedLines,
        isWhitespaceOnlyChange,
        detectMovedLines,
        computeLineStates,
        highlightLineAt,
        markHighlightedRanges,
        type TextRange,
        type LineRenderContext,
    } from '../utils/highlight'
    import { editorTargetOptions, fetchOpenInTargets, peekOpenInTargets } from '../utils/openIn'
    import { isBrowserPreviewPath, isPreviewablePath } from '../utils/preview'
    import { eventToCombos } from '../utils/shortcuts'
    import { buildPrefix, indexAtOffset } from '../utils/virtual'
    import { wrappedRows } from '../utils/wrapRows'
    import CloseXIcon from './CloseXIcon.vue'
    import ThinkSpinner from './ThinkSpinner.vue'

    import type { BlameLine, DiffLine, EditorTarget, GitImage, OpenInTargets } from '@shared/types'

    interface Props {
        file: { path: string; staged: boolean } | null
        refresh?: () => Promise<unknown>
        commitHash?: string
        stashHash?: string
    }
    const props = defineProps<Props>()
    const emit = defineEmits<{ (e: 'close'): void; (e: 'show-preview', path: string): void }>()
    const notify = inject<(m: string, t?: ToastKind) => void>('notify', () => {})

    const ui = useUiStore()
    const repoStore = useRepoStore()

    const EDITOR_ICONS: Record<EditorTarget, FunctionalComponent> = {
        default: WithiconsFileText,
        vscode: VisualStudioCode,
        rider: Rider,
        kiro: Kiro,
        notepadpp: NotepadPlusPlus,
    }
    const editorTargets = ref<OpenInTargets | null>(null)
    const editorOptions = computed(() => editorTargetOptions(editorTargets.value))
    const canOpenInEditor = computed(() => {
        if (!props.file || !repoStore.repo) return false
        const entry = repoStore.repo.files.find(file => file.path === props.file?.path)
        return !entry || (entry.staged !== 'D' && entry.unstaged !== 'D')
    })
    /** Commit/stash diffs still open the current working-tree copy — say so in the tooltip. */
    const openEditorHint = computed(() => (props.commitHash || props.stashHash ? ' (current working tree)' : ''))

    watch(
        () => repoStore.repo?.path,
        repoPath => {
            if (!repoPath) {
                editorTargets.value = null
                return
            }
            editorTargets.value = peekOpenInTargets(repoPath)
            void fetchOpenInTargets(repoPath)
                .then(result => {
                    if (repoStore.repo?.path === repoPath) editorTargets.value = result
                })
                .catch(() => {})
        },
        { immediate: true }
    )

    function openEditor(target: EditorTarget) {
        const repoPath = repoStore.repo?.path
        if (!repoPath || !props.file) return
        window.api.openFileInEditor(target, repoPath, props.file.path).catch(error => notify(errorMessage(error), 'error'))
    }

    function openInBrowser() {
        const repoPath = repoStore.repo?.path
        if (!repoPath || !props.file) return
        window.api.openFileInBrowser(repoPath, props.file.path).catch(error => notify(errorMessage(error), 'error'))
    }

    localStorage.removeItem('ogit-diff-mode')

    type DiffViewMode = 'split' | 'inline' | 'compare'

    const FULL_FILE_CONTEXT = 999_999

    /** Split view: one pane temporarily takes the full width (the other is hidden). */
    const expandedPane = ref<'left' | 'right' | null>(null)
    /** Side whose full file content is being copied (spinner + double-click guard). */
    const copySide = ref<'left' | 'right' | null>(null)

    // shallowRef: up to 20k rows, always replaced wholesale — a deep ref would proxy every line on each full-array pass.
    const loadedLines = shallowRef<DiffLine[]>([])

    /** The `diff --git` / `snapshot` file header and the `@@` hunk headers — the rows the Headers toggle hides. */
    function isHeaderRow(line: DiffLine): boolean {
        if (line.type === 'hunk') return true
        return line.type === 'meta' && (line.text.startsWith('diff --git ') || line.text.startsWith('snapshot '))
    }

    /**
     * The rows on screen. Everything downstream (plans, tokenizer contexts, search, change navigation) indexes into this array, so hiding
     * the headers only drops rows here; notices such as the truncation marker are meta rows of another kind and always stay.
     */
    const lines = computed(() => (ui.diffShowHeaders ? loadedLines.value : loadedLines.value.filter(line => !isHeaderRow(line))))

    /**
     * Hunk ordinal (what `stageHunks` expects) keyed by the first changed line of each hunk — counted on the loaded rows, so hunk staging
     * keeps working while the header rows are hidden.
     */
    const hunkOfFirstChange = computed(() => {
        const map = new Map<DiffLine, number>()
        let hunk = -1
        let pending = false
        for (const line of loadedLines.value) {
            if (line.type === 'hunk') {
                hunk++
                pending = true
            } else if (pending && (line.type === 'add' || line.type === 'del')) {
                map.set(line, hunk)
                pending = false
            }
        }
        return map
    })
    const loading = ref(false)
    // Shared with FilePreviewModal (uiTransient), so a preview opened from a fullscreen diff opens fullscreen too.
    const { overlayFullscreen: isFullscreen } = storeToRefs(useUiTransientStore())
    // App.vue's Alt+Enter (the terminal panel's full-height gesture) toggles this when the diff is the overlay on top.
    defineExpose({ toggleFullscreen: () => (isFullscreen.value = !isFullscreen.value) })
    const meta = ref<{ binary: boolean; image: boolean } | null>(null)
    const images = ref<{ oldUrl: string | null; newUrl: string | null } | null>(null)

    /** Release the blob URLs backing the image diff (called on every reload and on unmount). */
    function revokeImages(): void {
        if (!images.value) return
        if (images.value.oldUrl) URL.revokeObjectURL(images.value.oldUrl)
        if (images.value.newUrl) URL.revokeObjectURL(images.value.newUrl)
        images.value = null
    }

    /** Raw IPC bytes → blob URL. Zero extra copies; data URLs would keep a ~1.37x string per image side. */
    function toObjectUrl(payload: GitImage | null): string | null {
        if (!payload?.data?.length) return null
        return URL.createObjectURL(new Blob([payload.data as unknown as BlobPart], { type: payload.mime }))
    }

    /** Commit both blob URLs for a loaded image pair — a stale sequence is dropped instead of leaking its URLs. */
    function setImageUrls(seq: number, oldImage: GitImage | null, newImage: GitImage | null): void {
        if (seq !== loadSeq) return
        images.value = { oldUrl: toObjectUrl(oldImage), newUrl: toObjectUrl(newImage) }
    }

    const diffBody = ref<HTMLElement | null>(null)
    const currentChange = ref(0)
    let loadSeq = 0

    // Virtual scrolling — only the rows in (and around) the viewport are rendered. Every diff row
    // is exactly `rowHeight` tall (white-space: pre, no wrapping), so offsets are pure arithmetic.
    const ROW_HEIGHT = 20
    const OVERSCAN_ROWS = 10
    const rowHeight = ref(ROW_HEIGHT)
    const scrollTop = ref(0)
    const viewportH = ref(0)
    const showToTop = ref(false)

    // Per-line highlight cache, keyed by the stable DiffLine objects of the current load.
    let htmlCache = new Map<DiffLine, string>()

    /* Blame-lens state lives above loadDiff: the immediate file watcher runs loadDiff() during setup,
       before anything declared further down is initialized (TDZ). */
    const LENS_DELAY_MS = 450
    const ZERO_HASH = '0000000000000000000000000000000000000000'
    const LENS_AVATARS = ['#FF4D6D', '#FF8A3D', '#58E06B', '#22D3A7', '#29A8FF', '#6B7CFF', '#A855F7', '#E879F9']

    const lens = ref<LensData | null>(null)
    const lensEl = ref<HTMLElement | null>(null)
    let lensTimer: number | undefined
    let blameKey = ''
    let blameFlight: Promise<void> | null = null
    const blameNew = shallowRef(new Map<number, BlameLine>())
    const blameOld = shallowRef(new Map<number, BlameLine>())
    const blameNewFailed = ref(false)

    const searchQuery = ref('')
    const searchInput = ref<HTMLInputElement | null>(null)
    const currentMatch = ref(0)

    async function loadDiff() {
        const seq = ++loadSeq
        loadedLines.value = []
        meta.value = null
        revokeImages()
        currentChange.value = 0
        showToTop.value = false
        htmlCache = new Map()
        hideLens()
        blameKey = ''
        blameFlight = null
        expandedPane.value = null
        copySide.value = null
        const f = props.file
        if (!f) return
        loading.value = true
        try {
            const context = ui.showEntireFile ? FULL_FILE_CONTEXT : undefined
            const ignoreWhitespace = ui.diffIgnoreWhitespace
            if (props.stashHash) {
                const [stashDiff, stashMeta] = await Promise.all([
                    window.api.stashFileDiff(props.stashHash, f.path, context, ignoreWhitespace),
                    window.api.stashFileMeta(props.stashHash, f.path),
                ])
                if (seq !== loadSeq) return
                loadedLines.value = stashDiff
                meta.value = stashMeta
                if (stashMeta.image) {
                    setImageUrls(seq, null, await window.api.stashImageVersion(props.stashHash, f.path))
                }
                return
            }
            if (props.commitHash) {
                const [commitDiff, commitMeta] = await Promise.all([
                    window.api.commitFileDiff(props.commitHash, f.path, context, ignoreWhitespace),
                    window.api.getCommitFileMeta(props.commitHash, f.path),
                ])
                if (seq !== loadSeq) return
                loadedLines.value = commitDiff
                meta.value = commitMeta
                if (commitMeta.image) {
                    setImageUrls(seq, null, await window.api.getCommitImageVersion(props.commitHash, f.path))
                }
                return
            }
            const [diff, diffMeta] = await Promise.all([
                window.api.diff(f.path, f.staged, context, ignoreWhitespace),
                window.api.diffMeta(f.path, f.staged),
            ])
            if (seq !== loadSeq) return
            loadedLines.value = diff
            meta.value = diffMeta
            if (diffMeta.image) {
                const [oldImage, newImage] = await Promise.all([
                    window.api.imageVersion(f.path, 'head'),
                    f.staged ? window.api.imageVersion(f.path, 'index') : window.api.imageVersion(f.path, 'workdir'),
                ])
                setImageUrls(seq, oldImage, newImage)
            }
        } catch {
            if (seq !== loadSeq) return
            loadedLines.value = []
            meta.value = null
        } finally {
            if (seq === loadSeq) loading.value = false
        }
    }

    watch(() => [props.file, props.commitHash, props.stashHash], loadDiff, { immediate: true })
    watch(() => [ui.showEntireFile, ui.diffIgnoreWhitespace], loadDiff)
    watch(
        () => ui.diffViewMode,
        () => {
            currentChange.value = 0
            if (ui.diffViewMode === 'inline') expandedPane.value = null
        }
    )

    /** Blob content for one side at the viewed revision — the full file, never the rendered diff rows. */
    function sideContent(side: 'left' | 'right') {
        const f = props.file
        if (!f) return null
        if (props.stashHash) {
            return side === 'left'
                ? window.api.commitFileContent(`${props.stashHash}^`, f.path)
                : window.api.stashFileContent(props.stashHash, f.path)
        }
        if (props.commitHash) {
            return window.api.commitFileContent(side === 'left' ? `${props.commitHash}^` : props.commitHash, f.path)
        }
        if (side === 'left') {
            // Staged diff is HEAD→index, unstaged is index→worktree.
            return f.staged ? window.api.commitFileContent('HEAD', f.path) : window.api.fileContent(f.path, true)
        }
        return window.api.fileContent(f.path, f.staged)
    }

    async function copyAll(side: 'left' | 'right') {
        if (copySide.value) return
        const f = props.file
        if (!f) return
        copySide.value = side
        try {
            const content = await sideContent(side)
            const text = content?.content
            if (text === null || text === undefined) {
                const reason = content?.binary
                    ? 'Binary file — nothing to copy'
                    : content?.tooLarge
                      ? 'File is too large to copy (1 MB limit)'
                      : 'Nothing to copy on this side'
                notify(reason, 'error')
                return
            }
            await navigator.clipboard.writeText(text)
            notify(side === 'left' ? 'Copied old code' : 'Copied new code', 'success')
        } catch (error) {
            notify(errorMessage(error), 'error')
        } finally {
            copySide.value = null
        }
    }

    const PANE_SIDES = ['left', 'right'] as const

    /** Old/New pane headers (with Copy all + Full width) — split and compare only, never for a full-file snapshot. */
    const showPaneHeads = computed(() => usesPlan.value && !fullFileView.value && !loading.value && !meta.value?.binary && !meta.value?.image)

    function togglePaneFull(side: 'left' | 'right') {
        expandedPane.value = expandedPane.value === side ? null : side
    }

    /* ---- Blame lens: hover a line number for per-line authorship (no BlameModal needed) ---- */
    interface LensTarget {
        type: DiffLine['type']
        oldNo: number | null
        newNo: number | null
    }
    interface LensData {
        /** Null = line has no revision to blame (uncommitted). */
        entry: BlameLine | null
        lineNo: number
        x: number
        y: number
    }

    function lensTargetOf(line: DiffLine | undefined): LensTarget | null {
        if (!line || line.type === 'hunk' || line.type === 'meta') return null
        return { type: line.type, oldNo: line.oldNo, newNo: line.newNo }
    }

    /**
     * Lazily blame both sides of the viewed revision (new side for added/context lines, old side for deleted ones). Workdir blames the
     * worktree (uncommitted lines surface as zero-hash), commit/stash views blame their trees. Cached per file+revision; the old side is
     * skipped for addition-only diffs.
     */
    async function ensureLensBlame(): Promise<void> {
        const f = props.file
        if (!f || meta.value?.binary || meta.value?.image) return
        const newRev = props.stashHash ?? props.commitHash ?? null
        const oldRev = props.stashHash ? `${props.stashHash}^` : props.commitHash ? `${props.commitHash}^` : 'HEAD'
        const key = `${f.path}|${newRev ?? 'worktree'}|${oldRev}`
        if (key === blameKey) return
        if (blameFlight) {
            await blameFlight.catch(() => {})
            if (key === blameKey) return
        }
        blameKey = key
        blameNew.value = new Map()
        blameOld.value = new Map()
        blameNewFailed.value = false
        const needOld = lines.value.some(line => line.type === 'del')
        const flight = (async () => {
            const [fresh, aged] = await Promise.all([
                window.api.blame(f.path, newRev ?? undefined).catch(() => null),
                needOld ? window.api.blame(f.path, oldRev).catch(() => null) : Promise.resolve(null),
            ])
            if (blameKey !== key) return
            if (fresh) blameNew.value = new Map(fresh.map(b => [b.lineNumber, b]))
            else blameNewFailed.value = true
            if (aged) blameOld.value = new Map(aged.map(b => [b.lineNumber, b]))
        })()
        blameFlight = flight
        try {
            await flight
        } finally {
            if (blameFlight === flight) blameFlight = null
        }
    }

    function resolveLens(target: LensTarget): { entry: BlameLine; lineNo: number } | { uncommitted: true; lineNo: number } | null {
        if (target.type === 'del') {
            if (target.oldNo === null || target.oldNo === undefined) return null
            const entry = blameOld.value.get(target.oldNo)
            return entry ? { entry, lineNo: target.oldNo } : null
        }
        if (target.newNo === null || target.newNo === undefined) return null
        const entry = blameNew.value.get(target.newNo)
        if (entry) return { entry, lineNo: target.newNo }
        // Untracked file (or failed blame): added workdir lines have no revision to blame.
        if (blameNewFailed.value && target.type === 'add' && !props.commitHash && !props.stashHash) {
            return { uncommitted: true, lineNo: target.newNo }
        }
        return null
    }

    function openLens(target: LensTarget, x: number, y: number) {
        const found = resolveLens(target)
        if (!found) {
            lens.value = null
            return
        }
        lens.value = { entry: 'entry' in found ? found.entry : null, lineNo: found.lineNo, x: x + 14, y: y + 16 }
        nextTick(() => {
            const el = lensEl.value
            if (!el || !lens.value) return
            lens.value = {
                ...lens.value,
                x: Math.max(8, Math.min(x + 14, window.innerWidth - el.offsetWidth - 8)),
                y: Math.max(8, Math.min(y + 16, window.innerHeight - el.offsetHeight - 8)),
            }
        })
    }

    function scheduleLens(line: DiffLine | undefined, event: MouseEvent) {
        if (!ui.blameLens) return
        const target = lensTargetOf(line)
        if (!target) return
        window.clearTimeout(lensTimer)
        const { clientX, clientY } = event
        const ctx = `${props.file?.path}|${props.commitHash}|${props.stashHash}`
        lensTimer = window.setTimeout(() => {
            // File switched mid-hover — the numbers belong to another file.
            if (ctx !== `${props.file?.path}|${props.commitHash}|${props.stashHash}`) return
            void ensureLensBlame()
                .catch(() => {})
                .then(() => openLens(target, clientX, clientY))
        }, LENS_DELAY_MS)
    }

    function showLensNow(line: DiffLine | undefined, event: MouseEvent) {
        if (!ui.blameLens) return
        const target = lensTargetOf(line)
        if (!target) return
        window.clearTimeout(lensTimer)
        const { clientX, clientY } = event
        const ctx = `${props.file?.path}|${props.commitHash}|${props.stashHash}`
        void ensureLensBlame()
            .catch(() => {})
            .then(() => {
                // File switched mid-tap — the numbers belong to another file.
                if (ctx !== `${props.file?.path}|${props.commitHash}|${props.stashHash}`) return
                openLens(target, clientX, clientY)
            })
    }

    function hideLens() {
        window.clearTimeout(lensTimer)
        lens.value = null
    }

    function lensAvatarColor(name: string): string {
        let h = 0
        for (let i = 0; i < name.length; i++) h = (h * 31 + name.charCodeAt(i)) >>> 0
        return LENS_AVATARS[h % LENS_AVATARS.length]
    }

    const lensDatePattern = computed(() => ui.commitDateFormat.trim() || 'dd/MM/yyyy HH:mm')

    const sourceLabel = computed(() => {
        if (props.stashHash) return `${props.stashHash.slice(0, 7)} · stash`
        if (props.commitHash) return `${props.commitHash.slice(0, 7)} · commit`
        return props.file?.staged ? 'staged' : 'working directory'
    })

    const displayName = computed(() => props.file?.path.split('/').pop() ?? '')
    /** Folder part shown dimmed before the file name, so the name itself never truncates first. */
    const dirName = computed(() => {
        const path = props.file?.path ?? ''
        const slash = path.lastIndexOf('/')
        return slash > 0 ? path.slice(0, slash + 1) : ''
    })

    /** What each pane shows: staged diffs are HEAD→index, unstaged index→worktree (see `sideContent`). */
    const paneLabels = computed(() => {
        if (props.stashHash) {
            const short = props.stashHash.slice(0, 7)
            return { left: `${short}^`, right: `stash ${short}` }
        }
        if (props.commitHash) {
            const short = props.commitHash.slice(0, 7)
            return { left: `${short}^`, right: short }
        }
        return props.file?.staged ? { left: 'HEAD', right: 'Index' } : { left: 'Index', right: 'Working tree' }
    })

    /** Added / removed line counts for the header (of the loaded rows — a capped diff counts what it shows). */
    const diffStats = computed(() => {
        if (loading.value || meta.value?.binary || meta.value?.image || fullFileView.value) return null
        let added = 0
        let removed = 0
        for (const line of lines.value) {
            if (line.type === 'add') added++
            else if (line.type === 'del') removed++
        }
        return added || removed ? { added, removed } : null
    })

    /**
     * Preview button — markdown/JSON only, and only while the file exists in the viewed revision: a diff whose body is all deletions means
     * the file is gone from that tree (deleted by the commit/stash or removed from the worktree), so previewing it could only fail.
     */
    const previewable = computed(() => {
        if (!props.file || !isPreviewablePath(props.file.path)) return false
        // Keep the button out while the diff loads: a deleted file's lines are empty mid-flight and
        // would briefly look previewable before the all-`del` body arrives.
        if (loading.value) return false
        const body = lines.value.filter(line => line.type !== 'hunk' && line.type !== 'meta')
        return !(body.length > 0 && body.every(line => line.type === 'del'))
    })

    /** HTML is not rendered in the preview modal — the browser opens the worktree copy, so it follows the editor entries' gate. */
    const browserPreviewable = computed(() => !!props.file && isBrowserPreviewPath(props.file.path) && canOpenInEditor.value)

    /**
     * Snapshot fallback (ALL FILES on an unchanged file, in workdir/commit/stash): the main process rendered the full blob as context lines
     * instead of a diff. Detected by the `snapshot <file>` marker the fallbacks emit — real diffs start with `diff --git`, so this is
     * unambiguous. A viewer, not a diff.
     */
    const fullFileView = computed(() => {
        if (loading.value || meta.value?.binary || meta.value?.image) return false
        // Loaded rows, not `lines`: the marker is a header row and may be hidden.
        const first = loadedLines.value[0]
        return !!first && first.type === 'meta' && first.text.startsWith('snapshot ')
    })

    watch(fullFileView, value => {
        if (value) expandedPane.value = null
    })

    /** Split and compare both scroll over the split plan's rows; only inline walks `lines` directly. */
    const usesPlan = computed(() => ui.diffViewMode !== 'inline')
    const splitPlan = computed<SplitPlan | null>(() => (usesPlan.value ? buildSplitPlan(lines.value) : null))
    const comparePlan = computed<ComparePlan | null>(() =>
        ui.diffViewMode === 'compare' && splitPlan.value ? buildComparePlan(splitPlan.value) : null
    )

    function totalRows(): number {
        if (usesPlan.value) return splitPlan.value?.totalRows ?? 0
        return lines.value.length
    }

    /* ---- Variable row heights: a wrapped row grows to the visual lines its text needs, and the first row of a hunk whose `@@` header is
       hidden gets a band on top for the hidden-lines divider. The scroller then works in visual rows (one per `rowHeight`) through
       `layoutPrefix`; when neither applies the prefix is null and a layout row is a visual row, exactly as before. ---- */
    /** Height of the hidden-lines band — keep in step with `.diff-line.gap-before` in modern-ui.css. */
    const GAP_BAND_PX = 12

    interface WrapColumns {
        cell: number
        tabSize: number
        /** Text column width (px) of the inline view and of each pane — 0 when that side is not on screen. */
        inline: number
        left: number
        right: number
    }
    const wrapColumns = shallowRef<WrapColumns | null>(null)
    let clusterWidths = new Map<string, number>()
    let measureContext: CanvasRenderingContext2D | null = null
    let measuredFont = ''

    function measureCluster(cluster: string): number {
        let width = clusterWidths.get(cluster)
        if (width === undefined) {
            width = measureContext?.measureText(cluster).width ?? 0
            clusterWidths.set(cluster, width)
        }
        return width
    }

    /** Wrapped columns while wrapping (null until measured, or with wrap off — every line is then one row). */
    const activeWrapColumns = computed(() => (ui.diffWrap ? wrapColumns.value : null))

    /** Visual rows of one line's text in a column `side` wide. */
    function lineRows(line: DiffLine | undefined, side: 'inline' | 'left' | 'right'): number {
        const columns = activeWrapColumns.value
        // Header and notice rows never wrap (they ellipsize), so they always take one row.
        if (!columns || !line || line.type === 'hunk' || line.type === 'meta' || columns[side] <= 0) return 1
        return wrappedRows(line.text.slice(1), { cell: columns.cell, width: columns[side], tabSize: columns.tabSize, measure: measureCluster })
    }

    /** Extra visual rows for the hidden-lines band of a row that opens a hunk. */
    function gapRows(gap: boolean): number {
        return gap ? GAP_BAND_PX / rowHeight.value : 0
    }

    /** Visual-row prefix over the layout rows (inline: lines, split/compare: split-plan rows); null when every row is one visual row. */
    const layoutPrefix = computed<Float64Array | null>(() => {
        const gaps = hiddenGaps.value.first
        if (!activeWrapColumns.value && !gaps.size) return null
        if (!usesPlan.value) return buildPrefix(lines.value.map(line => lineRows(line, 'inline') + gapRows(gaps.has(line))))
        const plan = splitPlan.value
        if (!plan) return null
        const heights: number[] = []
        const pairRows = (left: DiffLine | undefined, right: DiffLine | undefined) =>
            Math.max(lineRows(left, 'left'), lineRows(right, 'right')) +
            gapRows((!!left && gaps.has(left)) || (!!right && gaps.has(right)))
        for (const segment of plan.segments) {
            if (segment.kind === 'hunk') {
                heights.push(1)
            } else if (segment.kind === 'ctx') {
                for (const line of segment.lines) heights.push(pairRows(line, line))
            } else {
                const rows = Math.max(segment.dels.length, segment.adds.length)
                for (let p = 0; p < rows; p++) heights.push(pairRows(segment.dels[p], segment.adds[p]))
            }
        }
        return buildPrefix(heights)
    })

    /** Visual row where layout row `row` starts. */
    function rowTop(row: number): number {
        const prefix = layoutPrefix.value
        return prefix ? prefix[Math.min(Math.max(row, 0), prefix.length - 1)]! : row
    }

    /** Layout row under visual row `visual`. */
    function rowAt(visual: number): number {
        const prefix = layoutPrefix.value
        return prefix ? indexAtOffset(prefix, visual) : Math.floor(visual)
    }

    function visualRowCount(): number {
        return rowTop(totalRows())
    }

    /** Explicit height for a wrapped row, so both split panes keep their rows level. */
    function rowStyle(row: number) {
        if (!layoutPrefix.value) return undefined
        return { height: `${(rowTop(row + 1) - rowTop(row)) * rowHeight.value}px` }
    }

    const virtualStart = computed(() => {
        if (!totalRows()) return 0
        return Math.max(0, rowAt(scrollTop.value / rowHeight.value) - OVERSCAN_ROWS)
    })
    const virtualEnd = computed(() =>
        Math.min(totalRows(), rowAt((scrollTop.value + (viewportH.value || 800)) / rowHeight.value) + 1 + OVERSCAN_ROWS)
    )
    const padTop = computed(() => rowTop(virtualStart.value) * rowHeight.value)
    const padBottom = computed(() => Math.max(0, (visualRowCount() - rowTop(virtualEnd.value)) * rowHeight.value))

    const virtualLines = computed(() =>
        lines.value.slice(virtualStart.value, virtualEnd.value).map((line, offset) => ({ line, i: virtualStart.value + offset }))
    )
    const virtualRows = computed(() => {
        const plan = splitPlan.value
        const rows: { row: SideBySideRow; i: number }[] = []
        if (!plan) return rows
        const start = virtualStart.value
        const end = virtualEnd.value
        for (let i = start; i < end; i++) rows.push({ row: splitRowAt(plan, i), i })
        return rows
    })

    /* ---- Compare view: each pane renders only its own lines; both follow the shared split-row scroll ---- */
    const COMPARE_GUTTER_W = 48
    /** Breathing room above the first and below the last compare row; the panes' side insets are `.pane-frame` padding. */
    const COMPARE_PAD_TOP = 4
    const COMPARE_PAD_BOTTOM = 8
    /**
     * Stage height a pane cannot show rows in (its horizontal scrollbar). The stage is a fixed viewport-tall box, so the spacer adds this
     * back or the last line ends up under the scrollbar. Re-read after every render — the virtualized rows decide whether the scrollbar
     * shows.
     */
    const paneChromeH = ref(0)

    interface ComparePaneRow extends CompareRow {
        i: number
        /** Explicit height while wrapping. */
        style?: { height: string }
    }
    interface CompareRibbon {
        key: number
        d: string
        kind: 'change' | 'add' | 'del'
        flash: boolean
    }

    /** Change segment under the pointer (a changed row on either side, or its ribbon) — highlighted on both sides and in the gutter. */
    const hoveredSegment = ref<number | null>(null)

    /** Segments [start, end) of change #`index` — briefly flashed after the change counter jumps to it. */
    function changeSegments(plan: SplitPlan, index: number): [number, number] {
        const startRow = plan.changeRows[index]
        if (startRow === undefined) return [-1, -1]
        const nextRow = plan.changeRows[index + 1]
        const end = nextRow === undefined ? plan.segments.length : indexAtOffset(plan.prefix, nextRow)
        return [indexAtOffset(plan.prefix, startRow), end]
    }

    const FLASH_MS = 900
    const flashedSegments = ref<[number, number] | null>(null)
    let flashTimer: number | undefined

    function flashChange(index: number) {
        const plan = splitPlan.value
        window.clearTimeout(flashTimer)
        flashedSegments.value = null
        if (!plan || ui.diffViewMode !== 'compare') return
        // Cleared first and set on the next tick, so a row still showing the last flash restarts its animation.
        nextTick(() => {
            flashedSegments.value = changeSegments(plan, index)
            flashTimer = window.setTimeout(() => (flashedSegments.value = null), FLASH_MS)
        })
    }

    function isFlashedSegment(segment: number): boolean {
        const range = flashedSegments.value
        return !!range && segment >= range[0] && segment < range[1]
    }

    function compareRowClass(row: ComparePaneRow, gaps: Map<DiffLine, string>) {
        const changed = !!row.line && row.line.type !== 'ctx'
        return [
            row.line?.type ?? 'blank',
            lineFlagClass(row.line),
            {
                'search-current': searchIndexMap.value.get(row.line) === currentMatch.value,
                'change-flash': changed && isFlashedSegment(row.segment),
                'gap-before': !!row.line && gaps.has(row.line),
            },
        ]
    }

    function onCompareRowEnter(row: ComparePaneRow, event: MouseEvent) {
        hoveredSegment.value = row.line && row.line.type !== 'ctx' ? row.segment : null
        scheduleLens(row.line, event)
    }
    const canStageHunks = computed(
        // A `-w` diff's hunks do not match the real patch, so staging them by ordinal would stage the wrong lines.
        () =>
            !props.commitHash &&
            !props.stashHash &&
            !!props.refresh &&
            !meta.value?.binary &&
            !fullFileView.value &&
            !ui.diffIgnoreWhitespace
    )

    function ribbonKind(dels: number, adds: number): CompareRibbon['kind'] {
        if (!dels) return 'add'
        if (!adds) return 'del'
        return 'change'
    }

    /**
     * Compare-view geometry in visual rows: the shared layout and each pane's segment starts, plus each pane's per-item prefix while
     * wrapping (null = every item is one row, so item index and visual row coincide).
     */
    const compareGeometry = computed(() => {
        const plan = splitPlan.value
        const compare = comparePlan.value
        const layout = layoutPrefix.value
        if (!plan || !compare) return null
        if (!layout) return { layout: plan.prefix, left: compare.left, right: compare.right, leftItems: null, rightItems: null }
        const gaps = hiddenGaps.value
        const leftRows = (line: DiffLine) => lineRows(line, 'left') + gapRows(gaps.left.has(line))
        const rightRows = (line: DiffLine) => lineRows(line, 'right') + gapRows(gaps.right.has(line))
        const left: number[] = []
        const right: number[] = []
        for (const segment of plan.segments) {
            if (segment.kind === 'hunk') {
                left.push(1)
                right.push(1)
            } else if (segment.kind === 'ctx') {
                for (const line of segment.lines) {
                    left.push(leftRows(line))
                    right.push(rightRows(line))
                }
            } else {
                for (const line of segment.dels) left.push(leftRows(line))
                for (const line of segment.adds) right.push(rightRows(line))
            }
        }
        const leftItems = buildPrefix(left)
        const rightItems = buildPrefix(right)
        return {
            layout: plan.prefix.map(row => layout[row]!),
            left: compare.left.map(item => leftItems[item]!),
            right: compare.right.map(item => rightItems[item]!),
            leftItems,
            rightItems,
        }
    })

    const compareView = computed(() => {
        const plan = splitPlan.value
        const compare = comparePlan.value
        const geometry = compareGeometry.value
        if (!plan || !compare || !geometry || !plan.segments.length) return null
        const h = rowHeight.value
        const viewRows = (viewportH.value || 800) / h
        const row = scrollTop.value / h

        const pane = (side: CompareSide) => {
            const itemsBySegment = side === 'left' ? compare.left : compare.right
            const sideSegments = side === 'left' ? geometry.left : geometry.right
            const items = side === 'left' ? geometry.leftItems : geometry.rightItems
            const itemTop = (item: number) => (items ? items[item]! : item)
            const itemAt = (visual: number) => (items ? indexAtOffset(items, visual) : Math.floor(visual))
            const top = compareSideOffset(geometry.layout, sideSegments, row)
            const total = itemsBySegment[plan.segments.length] ?? 0
            const start = Math.max(0, itemAt(top) - OVERSCAN_ROWS)
            const end = Math.min(total, itemAt(top + viewRows) + 1 + OVERSCAN_ROWS)
            const rows: ComparePaneRow[] = []
            for (let i = start; i < end; i++) {
                const style = items ? { height: `${(items[i + 1]! - items[i]!) * h}px` } : undefined
                rows.push({ ...compareRowAt(plan, itemsBySegment, side, i), i, style })
            }
            // The rendered window starts at a whole item; shifting it by the remainder keeps both panes on the shared scroll.
            return { top, rows, shift: (itemTop(start) - top) * h + COMPARE_PAD_TOP }
        }
        const left = pane('left')
        const right = pane('right')

        // One segment of slack each way: a side with no rows in a segment (pure add/delete) still needs its ribbon drawn.
        const first = Math.max(0, Math.min(indexAtOffset(geometry.left, left.top), indexAtOffset(geometry.right, right.top)) - 1)
        const last = Math.min(
            plan.segments.length - 1,
            Math.max(indexAtOffset(geometry.left, left.top + viewRows), indexAtOffset(geometry.right, right.top + viewRows)) + 1
        )
        const ribbons: CompareRibbon[] = []
        const w = COMPARE_GUTTER_W
        const mid = w / 2
        for (let s = first; s <= last; s++) {
            const segment = plan.segments[s]!
            if (segment.kind !== 'change') continue
            const rowsTop = COMPARE_PAD_TOP
            const leftTop = (geometry.left[s]! - left.top) * h + rowsTop
            const leftBottom = (geometry.left[s + 1]! - left.top) * h + rowsTop
            const rightTop = (geometry.right[s]! - right.top) * h + rowsTop
            const rightBottom = (geometry.right[s + 1]! - right.top) * h + rowsTop
            ribbons.push({
                key: s,
                kind: ribbonKind(segment.dels.length, segment.adds.length),
                flash: isFlashedSegment(s),
                d:
                    `M0 ${leftTop} C${mid} ${leftTop} ${mid} ${rightTop} ${w} ${rightTop} ` +
                    `L${w} ${rightBottom} C${mid} ${rightBottom} ${mid} ${leftBottom} 0 ${leftBottom}Z`,
            })
        }
        return { left, right, ribbons }
    })

    /**
     * Outline (red old side, green new side) around the hovered change block on each pane, in the ribbons' coordinates (relative to `.compare-stage`). A side with
     * no lines in the block (pure add/delete) gets a zero-height line where the block would sit.
     */
    const hoverScopes = computed(() => {
        const view = compareView.value
        const geometry = compareGeometry.value
        const plan = splitPlan.value
        const s = hoveredSegment.value
        const segment = s === null ? undefined : plan?.segments[s]
        if (!view || !geometry || s === null || segment?.kind !== 'change') return []
        const h = rowHeight.value
        const gaps = hiddenGaps.value
        const sides = [
            { side: 'left', pane: leftPaneEl.value, starts: geometry.left, top: view.left.top, first: segment.dels[0], gaps: gaps.left },
            { side: 'right', pane: rightPaneEl.value, starts: geometry.right, top: view.right.top, first: segment.adds[0], gaps: gaps.right },
        ] as const
        const scopes: { side: CompareSide; empty: boolean; style: Record<string, string> }[] = []
        for (const { side, pane, starts, top, first, gaps: sideGaps } of sides) {
            if (!pane || !pane.offsetWidth) continue
            // The hidden-lines band sits above the block's first line, outside the block.
            const band = first && sideGaps.has(first) ? GAP_BAND_PX : 0
            const y = (starts[s]! - top) * h + band + COMPARE_PAD_TOP
            const height = Math.max(0, (starts[s + 1]! - starts[s]!) * h - band)
            scopes.push({
                side,
                empty: height < 1,
                style: { top: `${y}px`, height: `${height}px`, left: `${pane.offsetLeft}px`, width: `${pane.clientWidth}px` },
            })
        }
        return scopes
    })

    const marks = computed(() => {
        const map = new Map<DiffLine, TextRange[]>()
        let i = 0
        while (i < lines.value.length) {
            if (lines.value[i].type !== 'del') {
                i++
                continue
            }

            const deleted: DiffLine[] = []
            while (i < lines.value.length && lines.value[i].type === 'del') deleted.push(lines.value[i++]!)
            const added: DiffLine[] = []
            while (i < lines.value.length && lines.value[i].type === 'add') added.push(lines.value[i++]!)

            for (const [line, ranges] of markChangedLines(deleted, added)) map.set(line, ranges)
        }
        return map
    })

    const wsOnly = computed(() => {
        const set = new Set<DiffLine>()
        for (let i = 0; i < lines.value.length - 1; i++) {
            if (lines.value[i].type === 'del' && lines.value[i + 1].type === 'add') {
                if (isWhitespaceOnlyChange(lines.value[i].text, lines.value[i + 1].text)) {
                    set.add(lines.value[i])
                    set.add(lines.value[i + 1])
                }
                i++
            }
        }
        return set
    })

    const movedLines = computed(() => detectMovedLines(lines.value))

    function lineFlagClass(line?: DiffLine): string {
        if (!line || (line.type !== 'add' && line.type !== 'del')) return ''
        if (movedLines.value.has(line)) return 'moved'
        if (wsOnly.value.has(line)) return 'ws-only'
        return ''
    }

    const hunkOfHeader = computed(() => {
        const map = new Map<DiffLine, number>()
        for (const line of loadedLines.value) if (line.type === 'hunk') map.set(line, map.size)
        return map
    })

    /**
     * Unchanged lines git left out before each hunk, labelled on the hunk's first row — drawn as a dashed divider while the `@@` rows are
     * hidden, so a jump in line numbers never passes for adjacent code. `first` marks the hunk's first line (inline/split rows), `left` /
     * `right` its first line on each side (compare panes list their sides separately).
     */
    const hiddenGaps = computed(() => {
        const first = new Map<DiffLine, string>()
        const left = new Map<DiffLine, string>()
        const right = new Map<DiffLine, string>()
        if (ui.diffShowHeaders || fullFileView.value) return { first, left, right }
        // New-side line numbers: the gap before a hunk is the same count of unchanged lines on both sides.
        let previousEnd = 0
        let label: string | null = null
        let needFirst = false
        let needLeft = false
        let needRight = false
        for (const line of loadedLines.value) {
            if (line.type === 'hunk') {
                const match = /^@@ -\d+(?:,\d+)? \+(\d+)(?:,(\d+))? @@/.exec(line.text)
                if (!match) continue
                const start = Number(match[1])
                const count = match[2] === undefined ? 1 : Number(match[2])
                // An empty new side (`+c,0`) names the line before the hunk instead of its first line.
                const before = count === 0 ? start : start - 1
                const gap = before - previousEnd
                previousEnd = count === 0 ? start : start + count - 1
                label = gap > 0 ? `⋯ ${gap} unchanged ${gap === 1 ? 'line' : 'lines'}` : null
                needFirst = needLeft = needRight = label !== null
                continue
            }
            if (!label || line.type === 'meta') continue
            if (needFirst) first.set(line, label)
            if (needLeft && line.type !== 'add') left.set(line, label)
            if (needRight && line.type !== 'del') right.set(line, label)
            needFirst = false
            if (line.type !== 'add') needLeft = false
            if (line.type !== 'del') needRight = false
        }
        return { first, left, right }
    })

    /** Split rows: the divider goes on both panes of the row holding the hunk's first line. */
    function splitRowGap(row: SideBySideRow): string | undefined {
        const gaps = hiddenGaps.value.first
        return (row.left && gaps.get(row.left)) || (row.right && gaps.get(row.right)) || undefined
    }

    /** Inline stage button: on the `@@` row while headers show, otherwise on the hunk's first changed line. */
    function inlineStageHunk(line: DiffLine): number | undefined {
        return ui.diffShowHeaders ? hunkOfHeader.value.get(line) : hunkOfFirstChange.value.get(line)
    }

    const changeStartIndexes = computed(() => {
        const indexes: number[] = []
        for (let i = 0; i < lines.value.length; i++) {
            const type = lines.value[i].type
            if ((type === 'add' || type === 'del') && lines.value[i - 1]?.type !== 'add' && lines.value[i - 1]?.type !== 'del') {
                indexes.push(i)
            }
        }
        return indexes
    })

    const changeIndexMap = computed(() => new Map(changeStartIndexes.value.map((lineIndex, i) => [lineIndex, i])))

    const changeCount = computed(() =>
        usesPlan.value ? (splitPlan.value?.changeRows.length ?? 0) : changeStartIndexes.value.length
    )

    let scrollAnimation: number | null = null

    function animateBodyScrollTo(target: number) {
        const body = diffBody.value
        if (!body) return
        const from = body.scrollTop
        const distance = target - from
        if (Math.abs(distance) < 4) return
        if (scrollAnimation) cancelAnimationFrame(scrollAnimation)
        if (Math.abs(distance) < 120) {
            body.scrollTo({ top: target })
            return
        }
        const duration = 160
        const start = performance.now()
        const step = (now: number) => {
            const t = Math.min((now - start) / duration, 1)
            const eased = 1 - Math.pow(1 - t, 3)
            body.scrollTo({ top: from + distance * eased })
            scrollAnimation = t < 1 ? requestAnimationFrame(step) : null
        }
        scrollAnimation = requestAnimationFrame(step)
    }

    /** Change #n → row offset: inline uses line indexes, split uses plan row indexes. */
    function scrollToChange(index: number) {
        const body = diffBody.value
        if (!body) return
        const rowIndex = usesPlan.value ? splitPlan.value?.changeRows[index] : changeStartIndexes.value[index]
        if (rowIndex === undefined) return
        animateBodyScrollTo(rowTop(rowIndex) * rowHeight.value)
    }

    function scrollToTop() {
        animateBodyScrollTo(0)
    }

    function goToChange(delta: number) {
        if (!changeCount.value) return
        currentChange.value = (currentChange.value + delta + changeCount.value) % changeCount.value
        nextTick(() => scrollToChange(currentChange.value))
        flashChange(currentChange.value)
    }

    function scrollToSearch(index: number) {
        const body = diffBody.value
        if (!body) return
        const hit = searchHits.value[index]
        if (!hit) return
        const rowIndex = usesPlan.value ? splitPlan.value?.lineRows[hit.index] : hit.index
        if (rowIndex === undefined || rowIndex < 0) return
        animateBodyScrollTo(rowTop(rowIndex) * rowHeight.value - (body.clientHeight - rowHeight.value) / 2)
    }

    function goToMatch(delta: number) {
        const count = searchHits.value.length
        if (!count) return
        currentMatch.value = (currentMatch.value + delta + count) % count
        nextTick(() => scrollToSearch(currentMatch.value))
    }

    function focusSearch() {
        searchInput.value?.focus()
    }

    function onGlobalKeyDown(event: KeyboardEvent) {
        if (eventToCombos(event).includes('Ctrl+F') && props.file) {
            event.preventDefault()
            focusSearch()
        }
    }

    async function actOnHunk(hunkOrdinal: number) {
        if (!props.file || !props.refresh) return
        try {
            // Fetched on click rather than kept per diff: the patch text is a second full copy of the diff, needed only to tell
            // an untracked file (no patch — nothing to stage hunk-wise) from a real one.
            const patch = await window.api.rawPatch(props.file.path, props.file.staged)
            if (patch.trim() === '') return
            await useUiTransientStore().withBusy(
                () => window.api.stageHunks(props.file!.path, props.file!.staged, [hunkOrdinal], props.file!.staged),
                props.file.staged ? 'Unstaging…' : 'Staging…'
            )
            await props.refresh()
            notify(props.file.staged ? 'Hunk unstaged' : 'Hunk staged', 'success')
        } catch (error) {
            notify(errorMessage(error))
        }
    }

    function renderOne(line: DiffLine, highlight: (content: string) => string): string {
        const content = line.text.slice(1)
        if (!content) return ''
        const ranges: { start: number; end: number; kind: 'diff' | 'search' }[] = []
        if (line.type === 'add' || line.type === 'del') {
            const mark = movedLines.value.has(line) ? null : (marks.value.get(line) ?? null)
            for (const [start, end] of mark ?? []) {
                if (end > start) {
                    ranges.push({ start: Math.min(start, content.length), end: Math.min(end, content.length), kind: 'diff' })
                }
            }
        }
        for (const [start, end] of searchRangesByLine.value.get(line) ?? []) {
            if (end > start) ranges.push({ start: Math.min(start, content.length), end: Math.min(end, content.length), kind: 'search' })
        }
        if (!ranges.length) return highlight(content)
        const points = [...new Set(ranges.flatMap(range => [range.start, range.end]))].sort((a, b) => a - b)
        const merged: { start: number; end: number; kind: 'diff' | 'search' }[] = []
        for (let i = 0; i < points.length - 1; i++) {
            const start = points[i]!
            const end = points[i + 1]!
            let kind: 'diff' | 'search' | null = null
            for (const range of ranges) {
                if (range.start <= start && end <= range.end) {
                    if (range.kind === 'search') {
                        kind = 'search'
                        break
                    }
                    kind = range.kind
                }
            }
            if (kind) merged.push({ start, end, kind })
        }
        const highlighted = highlight(content)
        return markHighlightedRanges(
            highlighted,
            content,
            merged.map(range => ({
                start: range.start,
                end: range.end,
                className: range.kind === 'search' ? 'search-hit' : undefined,
            }))
        )
    }

    const lineStates = computed(() => computeLineStates(lines.value, props.file?.path ?? ''))

    /** Cached per-line highlight (visible lines only, keyed by the stable DiffLine object). */
    function htmlFor(line: DiffLine | undefined, index: number | undefined): string {
        if (!line) return ''
        const cached = htmlCache.get(line)
        if (cached !== undefined) return cached
        const context = index !== undefined ? lineStates.value.context(index) : computeLineStates([line], props.file?.path ?? '').context(0)
        const html = highlightLineAt(line, context, renderOne)
        htmlCache.set(line, html)
        return html
    }

    interface SearchHit {
        line: DiffLine
        /** Line index in `lines` — split mode maps it to a row through the plan. */
        index: number
        ranges: [number, number][]
    }

    /**
     * Lowercase content per diff line, rebuilt once per diff load. Search re-scans every line on each keystroke, and lowercasing a 20k-line
     * whole-file view on every keystroke was the expensive half of find-in-diff.
     */
    const searchableLines = computed(() =>
        lines.value.map(line => (line.type === 'hunk' || line.type === 'meta' ? '' : line.text.slice(1).toLowerCase()))
    )

    const searchHits = computed<SearchHit[]>(() => {
        const query = searchQuery.value.trim()
        const hits: SearchHit[] = []
        if (!query || meta.value?.binary || meta.value?.image) return hits
        const lower = query.toLowerCase()
        const searchable = searchableLines.value
        for (let index = 0; index < lines.value.length; index++) {
            const line = lines.value[index]!
            if (line.type === 'hunk' || line.type === 'meta') continue
            const content = searchable[index]!
            const ranges: [number, number][] = []
            let from = 0
            while (from < content.length) {
                const i = content.indexOf(lower, from)
                if (i === -1) break
                ranges.push([i, i + query.length])
                from = i + query.length
            }
            if (ranges.length) hits.push({ line, index, ranges })
        }
        return hits
    })

    const searchRangesByLine = computed(() => {
        const map = new Map<DiffLine, [number, number][]>()
        for (const hit of searchHits.value) map.set(hit.line, hit.ranges)
        return map
    })

    const searchIndexMap = computed(() => {
        const map = new Map<DiffLine | undefined, number>()
        searchHits.value.forEach((hit, index) => map.set(hit.line, index))
        return map
    })

    const matchCount = computed(() => searchHits.value.length)

    const minimapEl = ref<HTMLElement | null>(null)
    const minimapCanvas = ref<HTMLCanvasElement | null>(null)
    const viewportEl = ref<HTMLElement | null>(null)
    const minimapVisible = ref(false)
    let minimapMapH = 0
    let resizeObserver: ResizeObserver | null = null
    let scrollSyncTimer: ReturnType<typeof setTimeout> | null = null

    type MinimapKind = 'add' | 'del'

    function minimapColors(): Record<MinimapKind, { color: string; alpha: number }> {
        const styles = getComputedStyle(document.documentElement)
        const get = (name: string) => styles.getPropertyValue(name).trim()
        return {
            add: { color: get('--green'), alpha: 0.5 },
            del: { color: get('--red'), alpha: 0.5 },
        }
    }

    function drawMinimapBar(
        ctx: CanvasRenderingContext2D,
        x: number,
        y: number,
        w: number,
        h: number,
        colors: Record<MinimapKind, { color: string; alpha: number }>,
        kind?: MinimapKind
    ) {
        if (!kind) return
        ctx.globalAlpha = colors[kind].alpha
        ctx.fillStyle = colors[kind].color
        ctx.fillRect(x, y, w, Math.max(h, 0.75))
    }

    function renderMinimap() {
        const canvas = minimapCanvas.value
        const strip = minimapEl.value
        if (!canvas || !strip) return
        const cssW = strip.clientWidth
        const stripH = strip.clientHeight
        if (!cssW || !stripH) return
        const split = usesPlan.value
        const plan = split ? splitPlan.value : null
        const rowCount = visualRowCount()
        if (!rowCount) return
        const barH = stripH / rowCount
        minimapMapH = barH * rowCount
        const dpr = window.devicePixelRatio || 1
        canvas.width = Math.round(cssW * dpr)
        canvas.height = Math.round(stripH * dpr)
        const ctx = canvas.getContext('2d')
        if (!ctx) return
        ctx.scale(dpr, dpr)
        ctx.clearRect(0, 0, cssW, stripH)
        const colors = minimapColors()
        const pad = 4
        const fullW = cssW - pad * 2
        const halfW = split ? (fullW - 2) / 2 : fullW
        const focused = split ? expandedPane.value : null
        const sideW = focused ? fullW : halfW
        const kindOf = (type?: DiffLine['type']): MinimapKind | undefined => (type === 'add' || type === 'del' ? type : undefined)
        if (split && plan) {
            // Iterate the plan directly — materializing a row wrapper per line just to draw bars would defeat it.
            for (let s = 0; s < plan.segments.length; s++) {
                const segment = plan.segments[s]!
                if (segment.kind !== 'change') continue
                const start = plan.prefix[s] ?? 0
                const rows = Math.max(segment.dels.length, segment.adds.length)
                for (let p = 0; p < rows; p++) {
                    const y = rowTop(start + p) * barH
                    const barRows = rowTop(start + p + 1) - rowTop(start + p)
                    if (focused !== 'right') {
                        drawMinimapBar(ctx, pad, y, sideW, barH * barRows, colors, kindOf(segment.dels[p]?.type))
                    }
                    if (focused !== 'left') {
                        const x = focused ? pad : pad + halfW + 2
                        drawMinimapBar(ctx, x, y, sideW, barH * barRows, colors, kindOf(segment.adds[p]?.type))
                    }
                }
            }
            return
        }
        lines.value.forEach((line, i) =>
            drawMinimapBar(ctx, pad, rowTop(i) * barH, fullW, (rowTop(i + 1) - rowTop(i)) * barH, colors, kindOf(line.type))
        )
    }

    function updateViewport() {
        const body = diffBody.value
        const vp = viewportEl.value
        if (!body || !vp || !minimapVisible.value) return
        const mapH = minimapMapH || minimapEl.value?.clientHeight || 0
        if (!mapH) return
        const ratio = body.clientHeight / body.scrollHeight
        vp.style.height = `${Math.max(ratio * mapH, 14)}px`
        vp.style.top = `${(body.scrollTop / body.scrollHeight) * mapH}px`
    }

    function updateMinimap() {
        const body = diffBody.value
        if (!body || !minimapEl.value) return
        const empty = !lines.value.length || meta.value?.binary || meta.value?.image
        const visible = !empty && body.scrollHeight > body.clientHeight + 1
        if (visible && !minimapVisible.value) {
            minimapVisible.value = true
            nextTick(() => {
                renderMinimap()
                updateViewport()
            })
            return
        }
        if (!visible) {
            minimapVisible.value = false
            return
        }
        renderMinimap()
        updateViewport()
    }

    function minimapScrollTo(event: MouseEvent) {
        const body = diffBody.value
        const strip = minimapEl.value
        if (!body || !strip) return
        const rect = strip.getBoundingClientRect()
        const mapH = minimapMapH || strip.clientHeight
        const target = ((event.clientY - rect.top) / mapH) * body.scrollHeight - body.clientHeight / 2
        body.scrollTo({ top: Math.max(0, Math.min(target, body.scrollHeight - body.clientHeight)) })
    }

    function onMinimapDown(event: MouseEvent) {
        event.preventDefault()
        minimapScrollTo(event)
        const move = (ev: MouseEvent) => minimapScrollTo(ev)
        const up = () => {
            window.removeEventListener('mousemove', move)
            window.removeEventListener('mouseup', up)
        }
        window.addEventListener('mousemove', move)
        window.addEventListener('mouseup', up)
    }

    function syncChangeCounter() {
        const body = diffBody.value
        if (!body || !changeCount.value || !body.scrollHeight) return
        const anchors = usesPlan.value ? (splitPlan.value?.changeRows ?? []) : changeStartIndexes.value
        if (!anchors.length) return
        const firstVisible = rowAt(body.scrollTop / rowHeight.value)
        let seen = 0
        for (const anchor of anchors) {
            if (anchor > firstVisible) break
            seen++
        }
        currentChange.value = Math.min(Math.max(seen - 1, 0), changeCount.value - 1)
    }

    function onBodyScroll() {
        hideLens()
        const body = diffBody.value
        if (body) scrollTop.value = body.scrollTop
        showToTop.value = !!body && body.scrollTop > rowHeight.value * 20
        updateViewport()
        if (scrollSyncTimer) clearTimeout(scrollSyncTimer)
        scrollSyncTimer = setTimeout(syncChangeCounter, 150)
    }

    const leftPaneEl = ref<HTMLElement | null>(null)
    const rightPaneEl = ref<HTMLElement | null>(null)
    let syncingX = false

    function onPaneScrollX(side: 'left' | 'right', event: Event) {
        if (syncingX) return
        const source = event.target as HTMLElement
        const target = side === 'left' ? rightPaneEl.value : leftPaneEl.value
        if (!target || target.scrollLeft === source.scrollLeft) return
        syncingX = true
        target.scrollLeft = source.scrollLeft
        requestAnimationFrame(() => {
            syncingX = false
        })
    }

    function resetPaneScroll() {
        if (leftPaneEl.value) leftPaneEl.value.scrollLeft = 0
        if (rightPaneEl.value) rightPaneEl.value.scrollLeft = 0
    }

    /** Stage height the pane cannot show rows in (0 for a hidden pane); both panes are read, as Full width hides one. */
    function paneChromeHeight(pane: HTMLElement | null): number {
        return pane?.offsetWidth ? viewportH.value - pane.clientHeight : 0
    }

    watch(
        compareView,
        view => {
            paneChromeH.value = view ? Math.max(paneChromeHeight(leftPaneEl.value), paneChromeHeight(rightPaneEl.value)) : 0
        },
        { flush: 'post' }
    )

    onBeforeUnmount(() => {
        window.clearTimeout(lensTimer)
        if (scrollAnimation) cancelAnimationFrame(scrollAnimation)
        resizeObserver?.disconnect()
        resizeObserver = null
        if (scrollSyncTimer) clearTimeout(scrollSyncTimer)
        window.removeEventListener('keydown', onGlobalKeyDown, true)
        // Invalidate any image fetch still in flight so setImageUrls() drops it instead of minting blob URLs nobody revokes.
        loadSeq++
        revokeImages()
    })

    onMounted(() => window.addEventListener('keydown', onGlobalKeyDown, true))

    /** Actual rendered row height (20px expected) — re-measured as a safety net. */
    function measureRowHeight() {
        const body = diffBody.value
        if (!body) return
        scrollTop.value = body.scrollTop
        viewportH.value = body.clientHeight
        // A wrapped row is several lines tall, so its box says nothing about the row unit.
        if (ui.diffWrap) return
        // A row opening a hunk carries the hidden-lines band on top of its line.
        const row = body.querySelector<HTMLElement>('.diff-line:not(.gap-before)')
        if (row && row.offsetHeight > 0) rowHeight.value = row.offsetHeight
    }

    /** Text column width of the first code row inside `scope` (0 when that pane is hidden or has no code row yet). */
    function codeColumnWidth(scope: ParentNode): number {
        const pre = scope.querySelector<HTMLElement>('.diff-line:not(.hunk):not(.meta) pre')
        return pre ? pre.getBoundingClientRect().width : 0
    }

    /** Wrap needs the monospace cell and each text column's width; re-read after every layout change. */
    function measureWrapColumns() {
        const body = diffBody.value
        if (!ui.diffWrap || !body) {
            wrapColumns.value = null
            return
        }
        const sample = body.querySelector<HTMLElement>('.diff-line:not(.hunk):not(.meta) pre')
        if (!sample) return
        const style = getComputedStyle(sample)
        measureContext ??= document.createElement('canvas').getContext('2d')
        if (!measureContext) return
        if (style.font !== measuredFont) {
            measuredFont = style.font
            measureContext.font = style.font
            clusterWidths = new Map()
        }
        const leftPane = body.querySelector('.split-pane.left')
        const rightPane = body.querySelector('.split-pane.right')
        const next: WrapColumns = {
            cell: measureContext.measureText('0'.repeat(100)).width / 100,
            tabSize: Number.parseFloat(style.tabSize) || 8,
            inline: usesPlan.value ? 0 : codeColumnWidth(body),
            left: usesPlan.value && leftPane ? codeColumnWidth(leftPane) : 0,
            right: usesPlan.value && rightPane ? codeColumnWidth(rightPane) : 0,
        }
        const current = wrapColumns.value
        const same =
            !!current &&
            current.cell === next.cell &&
            current.tabSize === next.tabSize &&
            current.inline === next.inline &&
            current.left === next.left &&
            current.right === next.right
        if (!same) wrapColumns.value = next
    }

    watch(searchQuery, () => {
        currentMatch.value = 0
        htmlCache = new Map()
        if (searchHits.value.length) nextTick(() => scrollToSearch(0))
    })
    watch(searchHits, () => {
        if (currentMatch.value >= searchHits.value.length) currentMatch.value = 0
    })

    watch([diffBody, minimapCanvas], ([body]) => {
        if (body && !resizeObserver)
            resizeObserver = new ResizeObserver(() => {
                viewportH.value = body.clientHeight
                measureWrapColumns()
                updateMinimap()
            })
        if (body && resizeObserver) resizeObserver.observe(body)
    })

    watch(
        [
            lines,
            splitPlan,
            expandedPane,
            () => ui.diffViewMode,
            () => ui.showEntireFile,
            () => ui.diffWrap,
            isFullscreen,
            () => ui.theme,
        ],
        () =>
            nextTick(() => {
                measureRowHeight()
                measureWrapColumns()
                resetPaneScroll()
                updateMinimap()
            })
    )
    // Rows only get their wrapped heights once the columns are measured — the minimap and spacers follow the new layout.
    watch(layoutPrefix, () => nextTick(updateMinimap))
</script>

<template>
    <div
        v-if="!file"
        class="diff-view empty"
        :class="{ fullscreen: isFullscreen }">
        <p>Select a file to view its diff</p>
    </div>
    <div
        v-else
        class="diff-view"
        :class="{ fullscreen: isFullscreen, 'full-file': fullFileView }">
        <div class="diff-header">
            <span
                class="diff-path"
                :title="file.path">
                <span
                    v-if="dirName"
                    class="diff-path-dir"
                    >{{ dirName }}</span
                ><strong>{{ displayName }}</strong>
            </span>
            <span class="diff-source diff-source-chip">{{ sourceLabel }}</span>
            <span
                v-if="diffStats"
                class="diff-stats"
                :title="`${diffStats.added} added, ${diffStats.removed} removed`">
                <span class="diff-stats-add">+{{ diffStats.added }}</span>
                <span class="diff-stats-del">−{{ diffStats.removed }}</span>
            </span>
            <span
                v-if="fullFileView"
                class="chip"
                title="Unchanged file — showing full content"
                >full file</span
            >
            <span
                v-if="loading"
                class="muted"
                >loading…</span
            >
            <div class="diff-header-center">
                <div
                    v-if="canOpenInEditor"
                    class="segmented diff-editor-actions"
                    role="group"
                    aria-label="Open in editor">
                    <button
                        v-for="option in editorOptions"
                        :key="option.target"
                        class="segmented-btn"
                        :data-editor="option.target"
                        :title="`Open in ${option.label}${openEditorHint}`"
                        :aria-label="`Open in ${option.label}`"
                        @click="openEditor(option.target)">
                        <component
                            :is="EDITOR_ICONS[option.target]"
                            width="15"
                            height="15" />
                    </button>
                </div>
                <button
                    v-if="previewable"
                    class="btn small diff-preview-btn"
                    title="Preview file (rendered markdown / pretty-printed JSON)"
                    @click="emit('show-preview', file.path)">
                    <i-lucide-eye
                        width="13"
                        height="13" />
                    Preview
                </button>
                <button
                    v-if="browserPreviewable"
                    class="btn small diff-browser-btn"
                    :title="`Open in browser${openEditorHint}`"
                    @click="openInBrowser">
                    <i-lucide-globe
                        width="13"
                        height="13" />
                    Browser
                </button>
                <!-- Full-file view has no Old/New pane heads, so its Copy lives here. -->
                <button
                    v-if="fullFileView"
                    class="btn small diff-copy-btn"
                    title="Copy the full file content"
                    :disabled="copySide !== null"
                    @click="copyAll('right')">
                    <ThinkSpinner
                        v-if="copySide === 'right'"
                        compact />
                    <i-lucide-copy
                        v-else
                        width="13"
                        height="13" />
                    Copy
                </button>
                <div class="segmented diff-header-actions">
                    <button
                        class="icon-btn"
                        :title="isFullscreen ? 'Exit fullscreen (Alt+Enter)' : 'Fullscreen (Alt+Enter)'"
                        @click="isFullscreen = !isFullscreen">
                        <i-lucide-minimize
                            v-if="isFullscreen"
                            width="15"
                            height="15" />
                        <i-lucide-maximize
                            v-else
                            width="15"
                            height="15" />
                    </button>
                    <button
                        class="icon-btn danger diff-close-btn"
                        title="Close diff"
                        @click="emit('close')">
                        <CloseXIcon />
                    </button>
                </div>
            </div>
        </div>

        <div class="diff-toolbar">
            <div
                class="segmented"
                role="group"
                aria-label="View mode">
                <button
                    class="segmented-btn labeled"
                    :class="{ active: ui.diffViewMode === 'inline' }"
                    title="Inline (unified) view"
                    @click="ui.diffViewMode = 'inline'">
                    <i-lucide-rows3
                        width="14"
                        height="14" />
                    Inline
                </button>
                <button
                    class="segmented-btn labeled"
                    :class="{ active: ui.diffViewMode === 'split' }"
                    title="Side-by-side view"
                    @click="ui.diffViewMode = 'split'">
                    <i-lucide-columns2
                        width="14"
                        height="14" />
                    Split
                </button>
                <button
                    class="segmented-btn labeled"
                    :class="{ active: ui.diffViewMode === 'compare' }"
                    title="Compare view — linked change blocks"
                    @click="ui.diffViewMode = 'compare'">
                    <i-lucide-git-compare-arrows
                        width="14"
                        height="14" />
                    Compare
                </button>
            </div>
            <div
                class="segmented"
                role="group"
                aria-label="Display options">
                <button
                    class="segmented-btn diff-headers-toggle"
                    :class="{ active: ui.diffShowHeaders }"
                    :title="ui.diffShowHeaders ? 'Hide diff and hunk headers' : 'Show diff and hunk headers'"
                    @click="ui.diffShowHeaders = !ui.diffShowHeaders">
                    <i-lucide-heading
                        width="14"
                        height="14" />
                </button>
                <button
                    class="segmented-btn diff-wrap-toggle"
                    :class="{ active: ui.diffWrap }"
                    :title="ui.diffWrap ? 'Stop wrapping long lines' : 'Wrap long lines'"
                    @click="ui.diffWrap = !ui.diffWrap">
                    <i-lucide-wrap-text
                        width="14"
                        height="14" />
                </button>
                <button
                    class="segmented-btn diff-whitespace-toggle"
                    :class="{ active: ui.diffIgnoreWhitespace }"
                    :title="ui.diffIgnoreWhitespace ? 'Show whitespace changes' : 'Hide whitespace changes (hunk staging is off meanwhile)'"
                    @click="ui.diffIgnoreWhitespace = !ui.diffIgnoreWhitespace">
                    <i-lucide-space
                        width="14"
                        height="14" />
                </button>
                <button
                    class="segmented-btn"
                    :class="{ active: ui.blameLens }"
                    title="Blame lens — hover a line number for authorship"
                    @click="ui.blameLens = !ui.blameLens">
                    <i-lucide-history
                        width="14"
                        height="14" />
                </button>
                <button
                    class="segmented-btn entire-file"
                    :class="{ active: ui.showEntireFile }"
                    :title="ui.showEntireFile ? 'Show diff only' : 'Show entire file'"
                    @click="ui.showEntireFile = !ui.showEntireFile">
                    <i-lucide-unfold-vertical
                        width="14"
                        height="14" />
                </button>
            </div>
            <div class="diff-search">
                <div class="diff-search-field">
                    <i-lucide-search
                        width="15"
                        height="15" />
                    <input
                        ref="searchInput"
                        v-model="searchQuery"
                        class="diff-search-input"
                        type="text"
                        placeholder="Find in diff…"
                        title="First Esc leaves the search box, second Esc closes the diff"
                        @keydown.enter.prevent="goToMatch(1)"
                        @keydown.escape.stop="searchInput?.blur()" />
                    <button
                        v-if="searchQuery"
                        type="button"
                        class="search-clear"
                        aria-label="Clear search"
                        @click="searchQuery = ''">
                        ×
                    </button>
                </div>
                <div class="diff-nav">
                    <button
                        class="icon-btn"
                        :disabled="!matchCount"
                        title="Previous match"
                        @click="goToMatch(-1)">
                        <i-lucide-arrow-up
                            width="15"
                            height="15" />
                    </button>
                    <span
                        class="chip diff-nav-counter"
                        :class="{ empty: !matchCount }"
                        >{{ matchCount ? currentMatch + 1 : 0 }}/{{ matchCount }}</span
                    >
                    <button
                        class="icon-btn"
                        :disabled="!matchCount"
                        title="Next match"
                        @click="goToMatch(1)">
                        <i-lucide-arrow-down
                            width="15"
                            height="15" />
                    </button>
                </div>
            </div>
            <div
                class="diff-nav"
                title="Navigate between changes">
                <button
                    class="icon-btn"
                    :disabled="!changeCount"
                    title="Previous change"
                    @click="goToChange(-1)">
                    <i-lucide-arrow-up
                        width="15"
                        height="15" />
                </button>
                <span
                    class="chip diff-nav-counter"
                    :class="{ empty: !changeCount }"
                    >{{ changeCount ? currentChange + 1 : 0 }}/{{ changeCount }}</span
                >
                <button
                    class="icon-btn"
                    :disabled="!changeCount"
                    title="Next change"
                    @click="goToChange(1)">
                    <i-lucide-arrow-down
                        width="15"
                        height="15" />
                </button>
                <span class="diff-nav-label">changes</span>
            </div>
        </div>

        <div
            v-if="showPaneHeads"
            class="diff-pane-heads"
            :class="{ compare: ui.diffViewMode === 'compare', 'with-minimap': minimapVisible }">
            <div
                v-for="side in PANE_SIDES"
                :key="side"
                class="diff-pane-head"
                :class="[side, { hidden: expandedPane !== null && expandedPane !== side }]">
                <span class="diff-pane-tag">{{ side === 'left' ? 'Old' : 'New' }}</span>
                <span class="diff-pane-rev">{{ paneLabels[side] }}</span>
                <span class="diff-pane-actions">
                    <button
                        type="button"
                        class="icon-btn split-pane-btn"
                        :data-side="side"
                        data-action="copy"
                        :disabled="copySide !== null"
                        :title="copySide === side ? 'Copying…' : `Copy all ${side === 'left' ? 'old' : 'new'} code`"
                        @click="copyAll(side)">
                        <ThinkSpinner
                            v-if="copySide === side"
                            compact />
                        <i-lucide-copy
                            v-else
                            width="14"
                            height="14" />
                    </button>
                    <button
                        type="button"
                        class="icon-btn split-pane-btn"
                        :data-side="side"
                        data-action="full"
                        :class="{ active: expandedPane === side }"
                        :title="expandedPane === side ? 'Restore side-by-side view' : `Full width — ${side === 'left' ? 'old' : 'new'} code`"
                        @click="togglePaneFull(side)">
                        <i-lucide-minimize
                            v-if="expandedPane === side"
                            width="14"
                            height="14" />
                        <i-lucide-maximize
                            v-else
                            width="14"
                            height="14" />
                    </button>
                </span>
            </div>
        </div>

        <div class="diff-main">
            <div
                ref="diffBody"
                class="diff-body"
                :class="{
                    split: usesPlan,
                    compare: ui.diffViewMode === 'compare',
                    wrap: ui.diffWrap,
                    'expand-left': expandedPane === 'left',
                    'expand-right': expandedPane === 'right',
                }"
                @scroll.passive="onBodyScroll">
                <div
                    v-if="loading"
                    class="diff-loading">
                    <div class="busy-card">
                        <ThinkSpinner suffix="Loading diff…" />
                    </div>
                </div>

                <template v-else-if="meta?.image">
                    <div class="image-diff">
                        <figure>
                            <figcaption>Previous</figcaption>
                            <img
                                v-if="images?.oldUrl"
                                :src="images.oldUrl"
                                alt="previous version" />
                            <div
                                v-else
                                class="image-empty">
                                No image
                            </div>
                        </figure>
                        <figure>
                            <figcaption>Current</figcaption>
                            <img
                                v-if="images?.newUrl"
                                :src="images.newUrl"
                                alt="current version" />
                            <div
                                v-else
                                class="image-empty">
                                No image
                            </div>
                        </figure>
                    </div>
                </template>

                <div
                    v-else-if="meta?.binary"
                    class="diff-empty">
                    Binary file differs — content not shown
                </div>

                <template v-else-if="ui.diffViewMode === 'compare' && compareView">
                    <!-- Sticky stage the height of the viewport; the spacer below gives the body its split-row scroll height. -->
                    <div
                        class="compare-stage"
                        :style="{ height: `${viewportH}px` }"
                        @mouseleave="hoveredSegment = null">
                        <div class="pane-frame left">
                            <div
                                ref="leftPaneEl"
                                class="split-pane left"
                                @scroll.passive="onPaneScrollX('left', $event)">
                                <div
                                    class="split-pane-content"
                                    :style="{ transform: `translateY(${compareView.left.shift}px)` }">
                                    <template
                                        v-for="r in compareView.left.rows"
                                        :key="r.i">
                                        <div
                                            v-if="r.hunkHeader"
                                            class="split-hunk-separator"
                                            :title="r.hunkHeader.text">
                                            <pre>{{ r.hunkHeader.text }}</pre>
                                        </div>
                                        <div
                                            v-else
                                            class="diff-line half"
                                            :class="compareRowClass(r, hiddenGaps.left)"
                                            :style="r.style"
                                            :data-search="searchIndexMap.get(r.line)"
                                            @mouseenter="event => onCompareRowEnter(r, event)"
                                            @mouseleave="hideLens">
                                            <span
                                                class="ln"
                                                @click.stop="event => showLensNow(r.line, event)"
                                                >{{ r.line?.oldNo ?? '' }}</span
                                            >
                                            <pre
                                                v-if="r.line"
                                                :data-gap="hiddenGaps.left.get(r.line)"
                                                v-html="htmlFor(r.line, r.index)" />
                                        </div>
                                    </template>
                                </div>
                            </div>
                        </div>
                        <div class="compare-gutter">
                            <svg
                                class="compare-ribbons"
                                :width="COMPARE_GUTTER_W"
                                :height="viewportH"
                                aria-hidden="true">
                                <defs>
                                    <linearGradient
                                        id="compare-ribbon-change"
                                        x1="0"
                                        x2="1"
                                        y1="0"
                                        y2="0">
                                        <stop
                                            offset="0"
                                            class="compare-stop-del" />
                                        <stop
                                            offset="1"
                                            class="compare-stop-add" />
                                    </linearGradient>
                                    <linearGradient
                                        id="compare-ribbon-change-hovered"
                                        x1="0"
                                        x2="1"
                                        y1="0"
                                        y2="0">
                                        <stop
                                            offset="0"
                                            class="compare-stop-del hovered" />
                                        <stop
                                            offset="1"
                                            class="compare-stop-add hovered" />
                                    </linearGradient>
                                    <linearGradient
                                        id="compare-ribbon-change-edge"
                                        x1="0"
                                        x2="1"
                                        y1="0"
                                        y2="0">
                                        <stop
                                            offset="0"
                                            class="compare-stop-del edge" />
                                        <stop
                                            offset="1"
                                            class="compare-stop-add edge" />
                                    </linearGradient>
                                </defs>
                                <path
                                    v-for="ribbon in compareView.ribbons"
                                    :key="ribbon.key"
                                    class="compare-ribbon"
                                    :class="[ribbon.kind, { hovered: ribbon.key === hoveredSegment, flash: ribbon.flash }]"
                                    @mouseenter="hoveredSegment = ribbon.key"
                                    :d="ribbon.d" />
                            </svg>
                        </div>
                        <div class="pane-frame right">
                            <div
                                ref="rightPaneEl"
                                class="split-pane right"
                                @scroll.passive="onPaneScrollX('right', $event)">
                                <div
                                    class="split-pane-content"
                                    :style="{ transform: `translateY(${compareView.right.shift}px)` }">
                                    <template
                                        v-for="r in compareView.right.rows"
                                        :key="r.i">
                                        <div
                                            v-if="r.hunkHeader"
                                            class="split-hunk-separator"
                                            :title="r.hunkHeader.text">
                                            <pre>{{ r.hunkHeader.text }}</pre>
                                        </div>
                                        <div
                                            v-else
                                            class="diff-line half"
                                            :class="compareRowClass(r, hiddenGaps.right)"
                                            :style="r.style"
                                            :data-search="searchIndexMap.get(r.line)"
                                            @mouseenter="event => onCompareRowEnter(r, event)"
                                            @mouseleave="hideLens">
                                            <span
                                                class="ln"
                                                @click.stop="event => showLensNow(r.line, event)"
                                                >{{ r.line?.newNo ?? '' }}</span
                                            >
                                            <pre
                                                v-if="r.line"
                                                :data-gap="hiddenGaps.right.get(r.line)"
                                                v-html="htmlFor(r.line, r.index)" />
                                        </div>
                                    </template>
                                </div>
                            </div>
                        </div>
                        <div
                            v-for="scope in hoverScopes"
                            :key="scope.side"
                            class="compare-scope"
                            :class="[scope.side, { empty: scope.empty }]"
                            :style="scope.style" />
                    </div>
                    <div
                        :style="{
                            height: `${Math.max(0, visualRowCount() * rowHeight + COMPARE_PAD_TOP + COMPARE_PAD_BOTTOM + paneChromeH - viewportH)}px`,
                        }" />
                </template>

                <template v-else-if="ui.diffViewMode === 'split'">
                    <div class="pane-frame left">
                        <div
                            ref="leftPaneEl"
                            class="split-pane left"
                            @scroll.passive="onPaneScrollX('left', $event)">
                            <div
                                class="split-pane-content"
                                :style="{ paddingTop: `${padTop}px`, paddingBottom: `${padBottom}px` }">
                                <template
                                    v-for="v in virtualRows"
                                    :key="v.i">
                                    <div
                                        v-if="v.row.hunkHeader"
                                        class="split-hunk-separator"
                                        :title="v.row.hunkHeader.text">
                                        <pre>{{ v.row.hunkHeader.text }}</pre>
                                    </div>
                                    <div
                                        v-else
                                        class="diff-line half"
                                        :class="[
                                            v.row.left?.type ?? 'blank',
                                            lineFlagClass(v.row.left),
                                            { 'search-current': searchIndexMap.get(v.row.left) === currentMatch, 'gap-before': !!splitRowGap(v.row) },
                                        ]"
                                        :style="rowStyle(v.i)"
                                        :data-change="v.row.change"
                                        :data-search="searchIndexMap.get(v.row.left)"
                                        @mouseenter="event => scheduleLens(v.row.left, event)"
                                        @mouseleave="hideLens">
                                        <span
                                            class="ln"
                                            @click.stop="event => showLensNow(v.row.left, event)"
                                            >{{ v.row.left?.oldNo ?? '' }}</span
                                        >
                                        <pre
                                            v-if="v.row.left"
                                            :data-gap="splitRowGap(v.row)"
                                            v-html="htmlFor(v.row.left, v.row.leftIndex)" />
                                        <pre
                                            v-else
                                            :data-gap="splitRowGap(v.row)"></pre>
                                    </div>
                                </template>
                            </div>
                        </div>
                    </div>
                    <div class="pane-frame right">
                        <div
                            ref="rightPaneEl"
                            class="split-pane right"
                            @scroll.passive="onPaneScrollX('right', $event)">
                            <div
                                class="split-pane-content"
                                :style="{ paddingTop: `${padTop}px`, paddingBottom: `${padBottom}px` }">
                                <template
                                    v-for="v in virtualRows"
                                    :key="v.i">
                                    <div
                                        v-if="v.row.hunkHeader"
                                        class="split-hunk-separator"
                                        :title="v.row.hunkHeader.text">
                                        <pre>{{ v.row.hunkHeader.text }}</pre>
                                    </div>
                                    <div
                                        v-else
                                        class="diff-line half"
                                        :class="[
                                            v.row.right?.type ?? 'blank',
                                            lineFlagClass(v.row.right),
                                            { 'search-current': searchIndexMap.get(v.row.right) === currentMatch, 'gap-before': !!splitRowGap(v.row) },
                                        ]"
                                        :style="rowStyle(v.i)"
                                        :data-change="v.row.change"
                                        :data-search="searchIndexMap.get(v.row.right)"
                                        @mouseenter="event => scheduleLens(v.row.right, event)"
                                        @mouseleave="hideLens">
                                        <span
                                            class="ln"
                                            @click.stop="event => showLensNow(v.row.right, event)"
                                            >{{ v.row.right?.newNo ?? '' }}</span
                                        >
                                        <pre
                                            v-if="v.row.right"
                                            :data-gap="splitRowGap(v.row)"
                                            v-html="htmlFor(v.row.right, v.row.rightIndex)" />
                                        <pre
                                            v-else
                                            :data-gap="splitRowGap(v.row)"></pre>
                                    </div>
                                </template>
                            </div>
                        </div>
                    </div>
                </template>

                <template v-else>
                    <div
                        class="diff-spacer"
                        :style="{ height: `${padTop}px` }" />
                    <div
                        v-for="v in virtualLines"
                        :key="v.i"
                        class="diff-line"
                        :class="[
                            v.line.type,
                            lineFlagClass(v.line),
                            { 'search-current': searchIndexMap.get(v.line) === currentMatch, 'gap-before': hiddenGaps.first.has(v.line) },
                        ]"
                        :style="rowStyle(v.i)"
                        :data-change="changeIndexMap.get(v.i)"
                        :data-search="searchIndexMap.get(v.line)"
                        @mouseenter="event => scheduleLens(v.line, event)"
                        @mouseleave="hideLens">
                        <span
                            class="ln"
                            @click.stop="event => showLensNow(v.line, event)"
                            >{{ v.line.oldNo ?? '' }}</span
                        >
                        <span
                            class="ln"
                            @click.stop="event => showLensNow(v.line, event)"
                            >{{ v.line.newNo ?? '' }}</span
                        >
                        <!-- eslint-disable-next-line vue/no-v-html -->
                        <pre
                            :data-gap="hiddenGaps.first.get(v.line)"
                            v-html="htmlFor(v.line, v.i)" />
                        <button
                            v-if="canStageHunks && inlineStageHunk(v.line) !== undefined"
                            class="detail-action hunk-action"
                            :title="file.staged ? 'Unstage this hunk' : 'Stage just this hunk'"
                            @click="actOnHunk(inlineStageHunk(v.line)!)">
                            {{ file.staged ? '− Unstage hunk' : '+ Stage hunk' }}
                        </button>
                    </div>
                    <div
                        class="diff-spacer"
                        :style="{ height: `${padBottom}px` }" />
                    <div
                        v-if="lines.length === 0 && !loading"
                        class="diff-empty">
                        {{ ui.diffIgnoreWhitespace ? 'Only whitespace changes — turn off Hide whitespace to see them' : 'No textual changes' }}
                    </div>
                </template>
            </div>

            <div
                v-show="minimapVisible && !fullFileView"
                ref="minimapEl"
                class="diff-minimap"
                title="Minimap — click or drag to navigate"
                @mousedown="onMinimapDown">
                <canvas ref="minimapCanvas" />
                <div
                    ref="viewportEl"
                    class="minimap-viewport" />
            </div>

            <button
                v-if="showToTop && !loading"
                class="to-top-btn"
                title="Back to top"
                @click="scrollToTop">
                <i-lucide-arrow-up
                    width="16"
                    height="16" />
            </button>
        </div>
        <div
            v-if="lens"
            ref="lensEl"
            class="blame-lens-tip"
            :style="{ left: `${lens.x}px`, top: `${lens.y}px` }">
            <template v-if="lens.entry && lens.entry.hash !== ZERO_HASH">
                <span class="avatar-tip-author">
                    <span
                        class="avatar-tip-dot"
                        :style="{ background: lensAvatarColor(lens.entry.author) }"
                        >{{ lens.entry.author.trim().slice(0, 1).toUpperCase() }}</span
                    >
                    <strong>{{ lens.entry.author }}</strong>
                </span>
                <span
                    v-if="lens.entry.summary"
                    class="blame-lens-subject"
                    >{{ lens.entry.summary }}</span
                >
                <span class="avatar-tip-date"
                    >{{ formatDatePattern(lens.entry.date, lensDatePattern) }} · line {{ lens.lineNo }} ·
                    {{ lens.entry.hash.slice(0, 7) }}</span
                >
            </template>
            <template v-else>
                <span class="avatar-tip-author">
                    <strong>Uncommitted changes</strong>
                </span>
                <span class="avatar-tip-date">line {{ lens.lineNo }} · not in git history yet</span>
            </template>
        </div>
    </div>
</template>
