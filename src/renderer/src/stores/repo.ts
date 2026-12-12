import { errorMessage } from '@shared/errors'
import { assignLanes } from '@shared/lanes'
import { defineStore } from 'pinia'
import { computed, markRaw, ref, shallowRef, watch } from 'vue'

import { confirmDialog } from '../utils/confirm'
import { isConflicted } from '../utils/status'
import { useTerminalStore } from './terminal'
import { useUiTransientStore } from './uiTransient'
import { useWorkspaceStore } from './workspace'

import type { SettingsTabKey } from '../utils/settingsTabs'
import type { BranchInfo, CommitDetails, CommitFile, CommitNode, RepoState, RepoStatus, StashEntry } from '@shared/types'

const PAGE_SIZE = 500

/**
 * Commit objects are only ever replaced wholesale (never mutated field-by-field), so marking them raw keeps Pinia from wrapping every one
 * of potentially thousands of commits in a deep reactive proxy — a large chunk of renderer memory for big logs, with no behavioral
 * difference since the `commits` array itself stays reactive.
 */
function rawCommits(list: CommitNode[]): CommitNode[] {
    for (const commit of list) markRaw(commit)
    return list
}

/** Same commits in the same order with the same ref labels — every other field (parents, subject, lane) is fixed by hash and order. */
function sameLog(current: CommitNode[], next: CommitNode[]): boolean {
    if (current.length !== next.length) return false
    for (let i = 0; i < next.length; i++) {
        const before = current[i]!
        const after = next[i]!
        if (before.hash !== after.hash || before.refs.join('\0') !== after.refs.join('\0')) return false
    }
    return true
}

function sameBranchInfo(before: BranchInfo[], after: BranchInfo[]): boolean {
    if (before.length !== after.length) return false
    for (let i = 0; i < after.length; i++) {
        const a = before[i]!
        const b = after[i]!
        if (
            a.name !== b.name ||
            a.current !== b.current ||
            a.detached !== b.detached ||
            a.commitHash !== b.commitHash ||
            a.ahead !== b.ahead ||
            a.behind !== b.behind
        ) {
            return false
        }
    }
    return true
}

type BranchLists = { local: BranchInfo[]; remote: BranchInfo[] }

/**
 * Same local and remote branches in the same order — a refresh that found nothing new keeps the old list, so the sidebar and the palette do
 * not re-diff every row.
 */
function sameBranches(current: BranchLists | null, next: BranchLists): boolean {
    if (!current) return false
    return sameBranchInfo(current.local, next.local) && sameBranchInfo(current.remote, next.remote)
}

export interface RepoTab {
    path: string
    name: string
    /** Always assigned as `markRaw(status)` — status is replaced wholesale, so a deep proxy over every file entry of every tab buys nothing. */
    status: RepoStatus
}

interface PersistedSession {
    paths: string[]
    active: number
}

const SESSION_STORAGE_KEY = 'repo'
const LEGACY_SESSION_STORAGE_KEY = 'ogit-session'

function isPersistedSession(value: unknown): value is PersistedSession {
    if (!value || typeof value !== 'object') return false
    const candidate = value as { paths?: unknown; active?: unknown }
    return (
        Array.isArray(candidate.paths) &&
        candidate.paths.every(path => typeof path === 'string' && path.length > 0) &&
        Number.isInteger(candidate.active) &&
        (candidate.active as number) >= 0
    )
}

function parsePersistedSession(raw: string | null, wrapped: boolean): PersistedSession | null {
    if (!raw) return null
    try {
        const parsed: unknown = JSON.parse(raw)
        const value =
            wrapped && parsed && typeof parsed === 'object' && 'session' in parsed ? (parsed as { session?: unknown }).session : parsed
        return isPersistedSession(value) ? value : null
    } catch {
        return null
    }
}

function loadSavedSession(): { session: PersistedSession; fromLegacy: boolean } {
    try {
        const current = parsePersistedSession(localStorage.getItem(SESSION_STORAGE_KEY), true)
        if (current) return { session: current, fromLegacy: false }

        const legacy = parsePersistedSession(localStorage.getItem(LEGACY_SESSION_STORAGE_KEY), false)
        if (legacy) return { session: legacy, fromLegacy: true }
    } catch {}
    return { session: { paths: [], active: 0 }, fromLegacy: false }
}

export const useRepoStore = defineStore('repo', () => {
    const tabs = ref<RepoTab[]>([])
    const activeTab = ref(0)
    const commits = ref<CommitNode[]>([])
    /** Latest branch list for the active repo — kept here so the sidebar doesn't spawn a second branch fetch per refresh. */
    const branchList = shallowRef<{ local: BranchInfo[]; remote: BranchInfo[] } | null>(null)
    /** Latest tag data for the active repo — fetched alongside branches in refresh() so the sidebar reads from the store. */
    const tagList = shallowRef<{ name: string; hash: string }[]>([])
    const loadingTags = ref(false)
    const remoteTagNames = ref<string[]>([])
    const hasRemote = ref(false)
    const logLimit = ref(PAGE_SIZE)
    const hasMore = ref(false)
    const selectedFile = ref<{ path: string; staged: boolean } | null>(null)
    /** Conflicted file opened in ConflictView — mutually exclusive with selectedFile. */
    const selectedConflict = ref<{ path: string } | null>(null)
    const selectedCommit = ref<CommitNode | null>(null)
    const selectedStash = ref<StashEntry | null>(null)
    const booted = ref(false)
    const switchingWorkspace = ref(false)
    /** What the switch splash shows — never cleared, because the splash outlives `switchingWorkspace`. */
    const workspaceSwitch = ref({ from: '', to: '', opened: 0, total: 0 })
    /** Path of the repo whose status/commits are actually loaded — used to detect a mid-switch tab. */
    const loadedPath = ref<string | null>(null)
    /** When the last successful full refresh() finished — lets the watcher skip its own late echo. */
    let lastRefreshAt = 0
    // shallowRef: a large commit lists thousands of files and the list is only ever replaced wholesale.
    const commitFiles = shallowRef<CommitFile[]>([])
    const loadingCommitDetails = ref(false)
    /** True while a repo-switch-driven refresh is in flight — drives the small graph spinner (cache is painted underneath). */
    const refreshingRepo = ref(false)
    const commitMessage = ref('')
    const commitAuthor = ref('')
    const commitDate = ref('')
    const stashFiles = shallowRef<CommitFile[]>([])
    const repoState = ref<RepoState>({ merging: false, rebasing: false, cherryPicking: false })
    const loadedSession = loadSavedSession()
    const session = ref<PersistedSession>(loadedSession.session)
    let legacyMigrationPending = loadedSession.fromLegacy

    const ws = useWorkspaceStore()
    // migrate the legacy single session (localStorage 'repo') into the current workspace once
    if (!ws.getSession(ws.active) && session.value.paths.length) {
        ws.setSession(ws.active, { paths: [...session.value.paths], active: session.value.active })
    }

    const rebaseBase = ref<string | null>(null)
    const historyFile = ref<string | null>(null)
    const blameFile = ref<string | null>(null)
    /** Read-only preview (markdown / JSON) — path only, revision comes from selected commit/stash. */
    const previewFile = ref<string | null>(null)
    const toolsOpen = ref(false)
    /** Whether the reflog recovery viewer is open. */
    const reflogOpen = ref(false)
    /** Whether the keyboard-shortcuts help modal is open. */
    const shortcutsOpen = ref(false)
    /** Whether the command palette overlay is open. */
    const commandPaletteOpen = ref(false)
    /** Which tab the tools modal should show when it opens — the command palette's Settings rows set it before flipping `toolsOpen`. */
    const toolsTab = ref<SettingsTabKey>('general')

    const pendingFocusHash = ref<string | null>(null)
    /** Branch soloed in the graph (GitKraken-style focus) — view-only filter, never persisted. */
    const soloBranch = ref<string | null>(null)
    /** Files touched by the soloed branch's visible commits (Focus dimming) — null when not soloed. */
    const soloFiles = ref<string[] | null>(null)
    let tagLoadingRequests = 0
    let remoteTagRequest = 0
    const loadingRemoteTags = ref(false)
    /**
     * Last remote tag list per repo path. A tab switch paints it instead of going to the network; only fetch/pull, tag actions and
     * the TAGS refresh button (refreshWithTags) check the remote again. A repo not checked yet this session is checked once on open.
     */
    const remoteTagsByRepo = new Map<string, string[]>()

    async function loadTags(): Promise<{ name: string; hash: string }[]> {
        tagLoadingRequests++
        loadingTags.value = true
        try {
            return await window.api.tags()
        } finally {
            tagLoadingRequests--
            loadingTags.value = tagLoadingRequests > 0
        }
    }

    async function loadRemoteTags(targetPath: string): Promise<void> {
        const request = ++remoteTagRequest
        loadingRemoteTags.value = true
        try {
            const names = await window.api.remoteTags()
            if (request === remoteTagRequest && tabs.value[activeTab.value]?.path === targetPath) {
                remoteTagNames.value = names
                remoteTagsByRepo.set(targetPath, names)
            }
        } catch {
            if (request === remoteTagRequest && tabs.value[activeTab.value]?.path === targetPath) {
                remoteTagNames.value = []
            }
        } finally {
            if (request === remoteTagRequest) loadingRemoteTags.value = false
        }
    }

    const repo = computed<RepoStatus | null>(() => tabs.value[activeTab.value]?.status ?? null)
    /** True while the active tab still shows another repo's data (switch/new tab not refreshed yet). */
    const loadingRepo = computed(() => {
        const tab = tabs.value[activeTab.value]
        return !!tab && loadedPath.value !== tab.path
    })
    const conflicts = computed(() => repo.value?.files.filter(isConflicted).map(f => f.path) ?? [])

    /** Labels for the two sides of a conflict (shared by FilePanel and ConflictView). */
    const oursLabel = computed(() =>
        repoState.value.merging || repoState.value.cherryPicking || repoState.value.rebasing ? repo.value?.branch || 'current' : 'ours'
    )
    const theirsLabel = computed(() => {
        if (repoState.value.merging) return repoState.value.mergeSource || 'incoming'
        if (repoState.value.cherryPicking) return repoState.value.cherryPickSource || 'incoming'
        return 'theirs'
    })

    // ConflictView closes itself once its file no longer reports unmerged (resolved elsewhere or saved)
    watch(conflicts, list => {
        if (selectedConflict.value && !list.includes(selectedConflict.value.path)) selectedConflict.value = null
    })

    let restoringSession = false

    function syncSession() {
        if (restoringSession) return
        session.value = { paths: tabs.value.map(tab => tab.path), active: activeTab.value }
        ws.setSession(ws.active, { paths: [...session.value.paths], active: session.value.active })
        try {
            if (legacyMigrationPending) {
                localStorage.removeItem(LEGACY_SESSION_STORAGE_KEY)
                legacyMigrationPending = false
            }
        } catch {}
    }

    function addTab(status: RepoStatus) {
        void window.api.recentAdd(status.path).catch(() => {})
        const existingIndex = tabs.value.findIndex(tab => tab.path === status.path)
        if (existingIndex >= 0) {
            tabs.value[existingIndex].status = markRaw(status)
            activeTab.value = existingIndex
            syncSession()
            return
        }
        tabs.value.push({ path: status.path, name: status.name, status: markRaw(status) })
        activeTab.value = tabs.value.length - 1
        // Solo is per-repo view state — a newly opened repo always starts with the full graph,
        // even if it happens to have a branch with the same name as the previous solo.
        soloBranch.value = null
        syncSession()
        // The status is fresh but the graph still holds the previous repo's data — load it.
        // The just-computed status is passed through so refresh() doesn't spawn git status again
        // (skipped while restoring a workspace/init: selectTab refreshes exactly once at the end).
        if (!restoringSession) {
            void window.api
                .setActiveRepo(status.path)
                .then(() => refresh(status, true))
                .catch(() => {})
        }
    }

    /**
     * Open-folder flow shared by every entry point (Ctrl+O, the tab-bar menu, the command palette). A folder with no Git worktree gets an
     * explicit confirmation before `git init` — the app never initializes a repository on its own.
     */
    async function pickAndOpen(): Promise<void> {
        const uiTransient = useUiTransientStore()
        try {
            const result = await uiTransient.withBusy(() => window.api.pickAndOpen(), 'Opening repository…')
            if (!result) return
            if (result.kind === 'opened') {
                addTab(result.status)
                return
            }
            const ok = await confirmDialog({
                title: 'Initialize repository?',
                message: 'This folder is not a Git repository yet. Existing files are left untouched.',
                target: { label: 'Folder', rows: [{ icon: 'folder', path: result.dir }] },
                confirmLabel: 'Initialize',
                icon: 'init',
            })
            if (!ok) return
            const status = await uiTransient.withBusy(() => window.api.initRepo(result.dir), 'Initializing repository…')
            addTab(status)
        } catch (error) {
            uiTransient.notify(errorMessage(error), 'error')
        }
    }

    async function refresh(precomputedStatus?: RepoStatus, switching = false, withTags = false) {
        const targetPath = tabs.value[activeTab.value]?.path
        // Tag reload is opt-in: tab switches always need fresh tags (single active list),
        // other callers pass withTags only when the action actually touches tags.
        const needTags = switching || withTags
        if (switching) {
            refreshingRepo.value = true
            loadingTags.value = true
            remoteTagRequest++
            loadingRemoteTags.value = false
            // tags have no cached paint (unlike branches) — clear them so the sidebar never shows the previous repo's tags
            tagList.value = []
            remoteTagNames.value = targetPath ? (remoteTagsByRepo.get(targetPath) ?? []) : []
            hasRemote.value = false
        }
        try {
            // preserve scroll depth: if more pages were appended via loadMore, refetch the full depth
            const limit = Math.max(logLimit.value, commits.value.length)
            const solo = soloBranch.value
            const logPromise = (async () => {
                if (!solo) return window.api.log(limit)
                try {
                    return await window.api.logSolo(solo, limit)
                } catch {
                    // branch is gone (deleted upstream) — fall back to the full graph
                    soloBranch.value = null
                    return window.api.log(limit)
                }
            })()
            const tagsPromise = needTags ? loadTags() : Promise.resolve(null)
            const [status, log, branches, state, tags, remote, focused] = await Promise.all([
                precomputedStatus ? Promise.resolve(precomputedStatus) : window.api.status(),
                logPromise,
                window.api.branches(),
                window.api.repoState(),
                tagsPromise,
                window.api.hasRemote(),
                solo ? window.api.soloFiles(solo, limit).catch(() => [] as string[]) : Promise.resolve(null),
            ])
            if (!tabs.value.some(tab => tab.path === status.path)) return
            if (tabs.value[activeTab.value]?.path !== status.path) return
            // Watcher/focus refreshes usually return the log unchanged — keeping the old array spares GraphView rebuilding every
            // per-commit index and width over the whole (possibly load-more deep) log.
            if (!sameLog(commits.value, log)) commits.value = rawCommits(log)
            // A second solo may have started mid-flight — only apply files for the current one.
            if (soloBranch.value === solo) soloFiles.value = focused
            hasMore.value = log.length >= limit
            repoState.value = state
            if (!sameBranches(branchList.value, branches)) branchList.value = branches
            if (needTags && tags) tagList.value = tags
            hasRemote.value = remote
            loadedPath.value = status.path
            lastRefreshAt = Date.now()
            const index = tabs.value.findIndex(tab => tab.path === status.path)
            if (index >= 0) tabs.value[index].status = markRaw(status)
            // Remote tag lookup is network-bound; do not hold repository switching on it. A switch reuses the repo's last list.
            if (withTags || (switching && !remoteTagsByRepo.has(status.path))) void loadRemoteTags(status.path)
            return branches
        } catch (error) {
            // clear the loading overlay even on failure — the error dialog surfaces the problem
            if (targetPath && tabs.value[activeTab.value]?.path === targetPath) loadedPath.value = targetPath
            useUiTransientStore().notify(String(error))
            return undefined
        } finally {
            if (switching) refreshingRepo.value = false
        }
    }

    /**
     * Full refresh that also reloads local + remote tags (fetch/pull/tag mutations/tab switches). Plain refresh() skips tags on purpose —
     * most actions never touch them.
     */
    function refreshWithTags(precomputedStatus?: RepoStatus) {
        return refresh(precomputedStatus, false, true)
    }

    /**
     * Light refresh for frequent events (window focus): 1 git spawn instead of 4. Escalates to a full refresh only when the status actually
     * changed. Repo-changed watcher events still keep the full refresh() — except inside the short window where App.vue recognises the
     * event as the late echo of our own action and calls this as a cheap verification instead (see debouncedRefresh).
     */
    async function refreshStatusOnly() {
        if (useUiTransientStore().busy || switchingWorkspace.value) return
        const tab = tabs.value[activeTab.value]
        if (!tab || loadedPath.value !== tab.path) return
        try {
            const status = await window.api.status()
            if (tabs.value[activeTab.value]?.path !== status.path) return
            const prev = tabs.value[activeTab.value]?.status
            if (!prev) {
                tabs.value[activeTab.value].status = markRaw(status)
                return
            }
            // only swap the status object (and escalate) on a real change — an unconditional swap
            // would retrigger the sidebar's repo watcher on every focus, refetching tags for nothing
            if (statusSignature(prev) !== statusSignature(status)) {
                tabs.value[activeTab.value].status = markRaw(status)
                await refresh(status)
            }
        } catch {}
    }

    /**
     * Cheap path for the worktree watcher (file edits made outside git): only status can change — refs, branches and remotes are owned by
     * the `.git` watcher, so this never escalates to refresh(). Swap only on a real change (an unconditional swap refetches sidebar data).
     */
    async function refreshWorktreeStatus(): Promise<void> {
        if (useUiTransientStore().busy || switchingWorkspace.value) return
        const tab = tabs.value[activeTab.value]
        if (!tab || loadedPath.value !== tab.path) return
        try {
            const status = await window.api.status()
            if (tabs.value[activeTab.value]?.path !== status.path) return
            const prev = tabs.value[activeTab.value]?.status
            if (!prev) {
                tabs.value[activeTab.value].status = markRaw(status)
                return
            }
            if (statusSignature(prev) !== statusSignature(status)) tabs.value[activeTab.value].status = markRaw(status)
        } catch {}
    }

    /** Cheap change detector — avoids a full refresh when focus found nothing new. */
    function statusSignature(s: RepoStatus): string {
        return `${s.branch}|${s.ahead}|${s.behind}|${s.files.map(f => `${f.path}${f.staged}${f.unstaged}`).join(',')}`
    }

    /** Milliseconds since the last successful full refresh() — used to recognise the watcher's echo of our own action. */
    function refreshAge(): number {
        return Date.now() - lastRefreshAt
    }

    /**
     * Status-only refresh for actions that touch the index/worktree only (stage, unstage, discard, mark-resolved): the log, branches and
     * remote existence cannot change, so this skips those spawns. Unlike refreshStatusOnly() it runs INSIDE withBusy() and therefore must
     * not check the busy flag — and it never escalates, because the caller already knows exactly what changed.
     */
    async function refreshIndexStatus(): Promise<void> {
        if (switchingWorkspace.value) return
        const tab = tabs.value[activeTab.value]
        if (!tab || loadedPath.value !== tab.path) return
        try {
            const [status, state] = await Promise.all([window.api.status(), window.api.repoState()])
            if (tabs.value[activeTab.value]?.path !== status.path) return
            const index = tabs.value.findIndex(t => t.path === status.path)
            if (index >= 0) tabs.value[index].status = markRaw(status)
            repoState.value = state
        } catch {}
    }

    async function selectTab(index: number, precomputedStatus?: RepoStatus) {
        if (useUiTransientStore().busy) return
        const tab = tabs.value[index]
        if (!tab) return
        activeTab.value = index
        selectedFile.value = null
        selectedConflict.value = null
        selectedCommit.value = null
        selectedStash.value = null
        soloBranch.value = null
        syncSession()
        await window.api.setActiveRepo(tab.path).catch(() => {})
        // Stale-while-revalidate: paint the cached log and branch list for this repo instantly
        // (no git spawn), then refresh() over it with fresh data.
        if (loadedPath.value !== tab.path) {
            loadingTags.value = true
            tagList.value = []
            remoteTagNames.value = remoteTagsByRepo.get(tab.path) ?? []
            hasRemote.value = false
            const [cachedLog, cachedBranches] = await Promise.all([
                window.api.logCached(logLimit.value).catch(() => null),
                window.api.branchesCached().catch(() => null),
            ])
            if (cachedBranches) branchList.value = cachedBranches
            if (cachedLog && tabs.value[activeTab.value]?.path === tab.path) {
                commits.value = rawCommits(cachedLog)
                hasMore.value = cachedLog.length >= logLimit.value
                loadedPath.value = tab.path
            }
        }
        await refresh(precomputedStatus, true)
    }

    async function closeTab(index: number) {
        if (useUiTransientStore().busy) return
        const tab = tabs.value[index]
        if (!tab) return
        const shells = useTerminalStore().terminalCount(tab.path)
        const sessionNote =
            shells === 0 ? '' : shells === 1 ? ' Its terminal session also ends.' : ` Its ${shells} terminal sessions also end.`
        const ok = await confirmDialog({
            title: `Close ${tab.name}`,
            message: `The tab is removed from this workspace.${sessionNote}`,
            target: { label: 'Repository', rows: [{ icon: 'folder', path: tab.path }] },
            note: 'disk-safe',
            confirmLabel: 'Close repo',
            tone: 'danger',
            icon: 'close',
        })
        if (!ok) return
        const wasActive = index === activeTab.value
        // Closing the repo tab takes its shells with it (the renderer's state is memory-only, so a
        // killed pty would otherwise have no tab left to close it). Workspace switches do NOT call
        // this — they recycle git instances only, and their shells keep running.
        await useTerminalStore().closeRepoTerminals(tab.path)
        const stillOpen = await window.api.closeRepo(tab.path).catch(() => false)
        const remaining = tabs.value.filter((_, i) => i !== index)
        tabs.value = remaining
        activeTab.value = Math.max(0, activeTab.value > index ? activeTab.value - 1 : Math.min(activeTab.value, remaining.length - 1))
        if (!stillOpen) {
            commits.value = []
            selectedCommit.value = null
            selectedStash.value = null
            soloBranch.value = null
        }
        syncSession()
        if (wasActive && remaining.length > 0) {
            await selectTab(activeTab.value)
        }
    }

    async function setActive(index: number) {
        if (useUiTransientStore().busy) return
        activeTab.value = index
        await selectTab(index)
    }

    function reorderTabs(from: number, to: number) {
        if (from === to || from < 0 || to < 0 || from >= tabs.value.length || to >= tabs.value.length) return
        const [moved] = tabs.value.splice(from, 1)
        tabs.value.splice(to, 0, moved)
        const target = to
        if (activeTab.value === from) {
            activeTab.value = target
        } else if (from < activeTab.value && target >= activeTab.value) {
            activeTab.value--
        } else if (from > activeTab.value && target <= activeTab.value) {
            activeTab.value++
        }
        syncSession()
    }

    async function init() {
        restoringSession = true
        let paths: string[] = []
        try {
            const wsSession = ws.getSession(ws.active)
            const saved = wsSession ?? session.value
            const savedActivePath = saved.paths[saved.active]
            // Respect a deliberately empty workspace session (user closed every repo).
            // The recent-repo fallback is only for a workspace with no saved session at all (first run).
            paths = saved.paths.length
                ? saved.paths
                : wsSession
                  ? []
                  : (await window.api.recentList().catch(() => [] as string[])).slice(0, 1)
            // Open all repos concurrently — each openRepo is independent (per-instance status),
            // and sequential spawning is the dominant cost on Windows.
            const statuses = await Promise.all(paths.map(path => window.api.openPath(path).catch(() => null)))
            for (const status of statuses) {
                if (status) addTab(status)
            }
            const restoredActive = savedActivePath ? tabs.value.findIndex(tab => tab.path === savedActivePath) : -1
            if (restoredActive >= 0) {
                activeTab.value = restoredActive
                await selectTab(restoredActive, tabs.value[restoredActive]?.status)
            } else if (tabs.value.length > 0) {
                await selectTab(0)
            }
        } finally {
            const allOpened = paths.length > 0 && paths.every(p => tabs.value.some(tab => tab.path === p))
            restoringSession = false
            booted.value = true
            if (allOpened) syncSession()
        }
    }

    let loadingMore = false
    async function loadMore() {
        if (loadingMore || !hasMore.value || switchingWorkspace.value || useUiTransientStore().busy) return
        loadingMore = true
        try {
            const solo = soloBranch.value
            let page
            if (solo) {
                try {
                    page = await window.api.logSoloPage(solo, commits.value.length, PAGE_SIZE)
                } catch {
                    // branch is gone (deleted upstream) — fall back to the full graph
                    soloBranch.value = null
                    await refresh()
                    return
                }
            } else {
                page = await window.api.logPage(commits.value.length, PAGE_SIZE)
            }
            if (!page.length) {
                hasMore.value = false
                return
            }
            const seen = new Set(commits.value.map(c => c.hash))
            const fresh = page.filter(c => !seen.has(c.hash))
            // ref order may have shifted between pages (fetch/pull while scrolling) — if the
            // page mostly overlaps what we already have, a full refresh is the safe path
            if (fresh.length < page.length / 2) {
                await refresh()
                return
            }
            commits.value = [...commits.value, ...rawCommits(fresh)]
            assignLanes(commits.value)
            hasMore.value = fresh.length >= PAGE_SIZE
        } finally {
            loadingMore = false
        }
    }

    async function setSolo(branch: string | null) {
        if (useUiTransientStore().busy) return
        const next = branch?.trim() ? branch.trim() : null
        if (next === soloBranch.value) return
        soloBranch.value = next
        selectedCommit.value = null
        selectedFile.value = null
        pendingFocusHash.value = null
        await refresh()
    }

    async function openForSwitch(path: string) {
        const status = await window.api.openPath(path).catch(() => null)
        if (status) workspaceSwitch.value.opened++
        return status
    }

    /**
     * Switches to `name` and restores its saved session. `focusPath` selects one of the restored repos instead of the session's own active
     * tab (used by the command palette's cross-workspace repo search) — resolving it here keeps the single `selectTab` and avoids a second
     * `git status`.
     */
    async function switchWorkspace(name: string, focusPath?: string) {
        if (useUiTransientStore().busy) return
        if (name === ws.active || !ws.names.includes(name)) return
        const saved = ws.getSession(name) ?? { paths: [], active: 0 }
        workspaceSwitch.value = { from: ws.active, to: name, opened: 0, total: saved.paths.length }
        switchingWorkspace.value = true
        syncSession()
        ws.select(name)
        restoringSession = true
        try {
            const currentPaths = tabs.value.map(tab => tab.path)
            const targetPaths = new Set(saved.paths)
            // Recycle every repo the destination workspace does not open — nothing of it is left to
            // keep alive, so its git instance (and file watcher) can go.
            await Promise.all(
                currentPaths.filter(path => !targetPaths.has(path)).map(path => window.api.closeRepo(path).catch(() => false))
            )
            tabs.value = []
            activeTab.value = 0
            commits.value = []
            selectedFile.value = null
            selectedConflict.value = null
            selectedCommit.value = null
            selectedStash.value = null
            soloBranch.value = null
            // Open concurrently (order preserved by Promise.all) — sequential spawning dominates
            // the switch cost on Windows. Shared repos reuse their existing git instance. addTab
            // skips refresh/sync while restoringSession is set, so exactly one full refresh happens below.
            const statuses = await Promise.all(saved.paths.map(openForSwitch))
            for (const status of statuses) {
                if (status) addTab(status)
            }
            const focus = focusPath ?? saved.paths[saved.active]
            const restored = focus ? tabs.value.findIndex(tab => tab.path === focus) : -1
            if (restored >= 0) {
                activeTab.value = restored
                await selectTab(restored, tabs.value[restored]?.status)
            } else if (tabs.value.length > 0) {
                await selectTab(0)
            }
        } finally {
            // The splash's minimum visible time is owned by `useMinVisible` in App.vue — release the flag
            // as soon as the work is done so guards (`loadMore`, focus refresh) unblock promptly.
            switchingWorkspace.value = false
            restoringSession = false
        }
        syncSession()
    }

    // A commit hash names immutable content, so its details never go stale: revisiting a commit shows them without a git spawn.
    // Bounded (MRU) because a huge commit's file list is the bulk of the payload.
    const COMMIT_DETAILS_CACHE_MAX = 30
    const commitDetailsCache = new Map<string, CommitDetails>()
    let commitDetailsInFlight = false

    function cachedCommitDetails(hash: string): CommitDetails | undefined {
        const details = commitDetailsCache.get(hash)
        if (details) {
            commitDetailsCache.delete(hash)
            commitDetailsCache.set(hash, details)
        }
        return details
    }

    function cacheCommitDetails(hash: string, details: CommitDetails) {
        commitDetailsCache.set(hash, details)
        if (commitDetailsCache.size > COMMIT_DETAILS_CACHE_MAX) {
            commitDetailsCache.delete(commitDetailsCache.keys().next().value as string)
        }
    }

    function showCommitDetails(details: CommitDetails) {
        commitFiles.value = details.files
        commitMessage.value = details.message.trim()
        commitAuthor.value = details.author
        commitDate.value = details.date
    }

    /**
     * Loads the selected commit's details one request at a time. Holding an arrow key through the graph changes the selection
     * faster than git answers; firing a request per row queued spawns that the commit finally landed on had to wait behind.
     * Instead the running request, when done, moves straight on to whatever is selected by then and skips the rows in between.
     */
    async function loadSelectedCommitDetails() {
        if (commitDetailsInFlight) return
        commitDetailsInFlight = true
        let hash = selectedCommit.value?.hash
        while (hash && !commitDetailsCache.has(hash)) {
            try {
                // oxlint-disable-next-line no-await-in-loop -- one request at a time is the point of this loop
                cacheCommitDetails(hash, await window.api.commitDetails(hash))
            } catch {}
            const next = selectedCommit.value?.hash
            // Same selection: it loaded or failed, either way stop. A new one: load that instead.
            if (next === hash) break
            hash = next
        }
        commitDetailsInFlight = false
        const current = selectedCommit.value?.hash
        const details = current ? cachedCommitDetails(current) : undefined
        if (details) showCommitDetails(details)
        loadingCommitDetails.value = false
    }

    watch(
        () => selectedCommit.value?.hash,
        hash => {
            commitFiles.value = []
            commitMessage.value = ''
            commitAuthor.value = ''
            commitDate.value = ''
            const cached = hash ? cachedCommitDetails(hash) : undefined
            if (cached) showCommitDetails(cached)
            loadingCommitDetails.value = !!hash && !cached
            if (loadingCommitDetails.value) void loadSelectedCommitDetails()
        },
        { immediate: true }
    )

    watch(
        () => selectedCommit.value?.hash,
        hash => {
            if (hash && selectedStash.value) selectedStash.value = null
        }
    )

    watch(
        () => selectedStash.value?.hash,
        async hash => {
            stashFiles.value = []
            if (!hash) return
            try {
                const files = await window.api.stashFiles(hash)
                if (selectedStash.value?.hash === hash) stashFiles.value = files
            } catch {}
        },
        { immediate: true }
    )

    // Note: there is intentionally no watcher on activeTab — selectTab/addTab own the
    // refresh for their tab change, so a watcher here would only duplicate full reloads
    // (status + log + branches + state) on every switch.

    return {
        tabs,
        activeTab,
        commits,
        branchList,
        tagList,
        loadingTags,
        loadingRemoteTags,
        remoteTagNames,
        hasRemote,
        refreshingRepo,
        logLimit,
        hasMore,
        selectedFile,
        selectedConflict,
        selectedCommit,
        selectedStash,
        pendingFocusHash,
        soloBranch,
        soloFiles,
        setSolo,
        commitFiles,
        loadingCommitDetails,
        commitMessage,
        commitAuthor,
        commitDate,
        stashFiles,
        repoState,
        rebaseBase,
        historyFile,
        blameFile,
        previewFile,
        toolsOpen,
        toolsTab,
        reflogOpen,
        shortcutsOpen,
        commandPaletteOpen,
        repo,
        conflicts,
        oursLabel,
        theirsLabel,
        booted,
        switchingWorkspace,
        workspaceSwitch,
        loadingRepo,
        addTab,
        pickAndOpen,
        refresh,
        refreshWithTags,
        refreshStatusOnly,
        refreshWorktreeStatus,
        refreshAge,
        refreshIndexStatus,
        selectTab,
        setActive,
        reorderTabs,
        closeTab,
        init,
        loadMore,
        switchWorkspace,
    }
})
