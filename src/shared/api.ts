/**
 * The `window.api` surface, independent of the desktop shell. Each shell supplies an `ApiTransport` — Electron's preload maps it onto
 * `ipcRenderer`/`webFrame` (`src/preload/index.ts`), the Tauri adapter onto `invoke()`/`listen()` (`src/renderer/src/api/tauri.ts`) — so
 * the renderer sees exactly the same channels, arguments and error semantics on both.
 */
import type {
    AiConfig,
    AiContextScope,
    AiProvider,
    AiTestResult,
    AuthConfig,
    BlameLine,
    BranchInfo,
    CommitDetails,
    CommitFile,
    CommitFileDiff,
    CommitNode,
    ConflictVersions,
    DiffLine,
    DiffMeta,
    DiscardEntry,
    EditorTarget,
    FileContent,
    FileHistoryEntry,
    GithubUser,
    GitImage,
    GoModel,
    IgnoreRuleResult,
    IgnoreSource,
    MergeCheck,
    RemoteTestResult,
    RepoChangeSource,
    RepoStatus,
    StashReapplyResult,
    RebaseEntry,
    RebaseOutcome,
    RebaseContinueResult,
    ReflogEntry,
    SquashPlan,
    SshKeyInfo,
    SshTestResult,
    StashApplyResult,
    StashEntry,
    TerminalData,
    TerminalExit,
    TerminalShell,
    UndoPreview,
    LocalChangesMode,
    OpenInTargets,
    PickRepoResult,
    RepoState,
    UpdateProgress,
} from './types'

/** What a shell must provide. Channels and positional arguments are the IPC contract (`src/main/ipc/*` ↔ `src-tauri`). */
export interface ApiTransport {
    /** Request/response call; must reject with an `Error` whose message is the main-side error text. */
    invoke<T>(channel: string, ...args: unknown[]): Promise<T>
    /** Fire-and-forget message. */
    send(channel: string, ...args: unknown[]): void
    /** Subscribe to a main → renderer event; the listener receives the event's positional payload. Returns an unsubscribe. */
    on(channel: string, listener: (...args: never[]) => void): () => void
    /** Page zoom (not CSS `zoom` — see `setZoomFactor` below). */
    setZoomFactor(factor: number): void
}

export function createApi(t: ApiTransport) {
    return {
        pickAndOpen: (): Promise<PickRepoResult | null> => t.invoke('repo:pickAndOpen'),
        pickDirectory: (): Promise<string | null> => t.invoke('repo:pickDir'),
        clone: (url: string, parent?: string, folderName?: string): Promise<RepoStatus | null> =>
            t.invoke('repo:clone', url, parent, folderName),
        openPath: (dir: string): Promise<RepoStatus> => t.invoke('repo:openPath', dir),
        initRepo: (dir: string): Promise<RepoStatus> => t.invoke('repo:init', dir),
        setActiveRepo: (dir: string): Promise<void> => t.invoke('repo:setActive', dir),
        closeRepo: (dir?: string): Promise<boolean> => t.invoke('repo:close', dir),
        openTerminal: (dir: string): Promise<void> => t.invoke('app:openTerminal', dir),
        terminalCreate: (id: string, dir: string, cols: number, rows: number, shell: TerminalShell): Promise<boolean> =>
            t.invoke('terminal:create', id, dir, cols, rows, shell),
        terminalWrite: (id: string, data: string): Promise<boolean> => t.invoke('terminal:write', id, data),
        terminalResize: (id: string, cols: number, rows: number): Promise<boolean> => t.invoke('terminal:resize', id, cols, rows),
        terminalDispose: (id: string): Promise<boolean> => t.invoke('terminal:dispose', id),
        terminalDisposeRepo: (dir: string): Promise<number> => t.invoke('terminal:disposeRepo', dir),
        terminalDisposeAll: (): Promise<number> => t.invoke('terminal:disposeAll'),
        terminalAvailable: (): Promise<boolean> => t.invoke('terminal:available'),
        terminalShell: (shell: TerminalShell): Promise<string> => t.invoke('terminal:shell', shell),
        onTerminalData: (callback: (payload: TerminalData) => void): (() => void) => t.on('terminal:data', callback),
        onTerminalExit: (callback: (payload: TerminalExit) => void): (() => void) => t.on('terminal:exit', callback),
        openExternal: (url: string): Promise<void> => t.invoke('app:openExternal', url),
        openInFolder: (dir: string): Promise<void> => t.invoke('app:openInFolder', dir),
        openInVSCode: (dir: string): Promise<void> => t.invoke('app:openInVSCode', dir),
        openInKiro: (dir: string): Promise<void> => t.invoke('app:openInKiro', dir),
        openFileInEditor: (target: EditorTarget, repoPath: string, file: string): Promise<void> =>
            t.invoke('app:openFileInEditor', target, repoPath, file),
        openFileInBrowser: (repoPath: string, file: string): Promise<void> => t.invoke('app:openFileInBrowser', repoPath, file),
        revealInFolder: (repoPath: string, file: string): Promise<void> => t.invoke('app:revealInFolder', repoPath, file),
        getOpenInTargets: (dir: string): Promise<OpenInTargets> => t.invoke('app:getOpenInTargets', dir),
        openInRider: (dir: string): Promise<void> => t.invoke('app:openInRider', dir),
        openInVisualStudio: (dir: string): Promise<void> => t.invoke('app:openInVisualStudio', dir),
        getVersion: (): Promise<string> => t.invoke('app:getVersion'),
        clipboardHasImage: (): Promise<boolean> => t.invoke('app:clipboardHasImage'),
        getStatusAccelerators: (): Promise<boolean> => t.invoke('app:getStatusAccelerators'),
        setStatusAccelerators: (enabled: boolean): Promise<boolean> => t.invoke('app:setStatusAccelerators', enabled),
        getWorktreeWatcher: (): Promise<boolean> => t.invoke('app:getWorktreeWatcher'),
        setWorktreeWatcher: (enabled: boolean): Promise<boolean> => t.invoke('app:setWorktreeWatcher', enabled),
        // Windows only: GPU rendering, applied on the next launch.
        getHardwareAcceleration: (): Promise<boolean> => t.invoke('app:getHardwareAcceleration'),
        setHardwareAcceleration: (enabled: boolean): Promise<boolean> => t.invoke('app:setHardwareAcceleration', enabled),
        getLastCloneRoot: (): Promise<string> => t.invoke('app:getLastCloneRoot'),
        updateCanAuto: (): Promise<boolean> => t.invoke('update:canAuto'),
        /** `tag` is the release the update check found; the Tauri app downloads that release's feed, Electron's updater finds it itself. */
        updateDownload: (tag?: string): Promise<string> => t.invoke('update:download', tag),
        updateInstall: (): Promise<boolean> => t.invoke('update:install'),
        openReleasePage: (url: string): Promise<void> => t.invoke('update:openRelease', url),
        onUpdateProgress: (callback: (progress: UpdateProgress) => void): (() => void) => t.on('update:progress', callback),
        onUpdateDownloaded: (callback: (payload: { version: string }) => void): (() => void) => t.on('update:downloaded', callback),
        onUpdateError: (callback: (message: string) => void): (() => void) => t.on('update:error', callback),
        onChangelogOpen: (callback: () => void): (() => void) => t.on('changelog:open', callback),
        status: (): Promise<RepoStatus> => t.invoke('repo:status'),
        log: (limit?: number): Promise<CommitNode[]> => t.invoke('repo:log', limit),
        logCached: (limit?: number): Promise<CommitNode[] | null> => t.invoke('repo:logCached', limit),
        logPage: (offset: number, limit: number): Promise<CommitNode[]> => t.invoke('repo:logPage', offset, limit),
        logSolo: (branch: string, limit?: number): Promise<CommitNode[]> => t.invoke('repo:logSolo', branch, limit),
        logSoloPage: (branch: string, offset: number, limit: number): Promise<CommitNode[]> =>
            t.invoke('repo:logSoloPage', branch, offset, limit),
        commitDetails: (hash: string): Promise<CommitDetails> => t.invoke('commit:details', hash),
        commitBody: (hash: string, repoPath?: string): Promise<string | null> => t.invoke('commit:body', hash, repoPath),
        revertCommit: (hash: string): Promise<void> => t.invoke('commit:revert', hash),
        checkoutCommit: (hash: string): Promise<void> => t.invoke('commit:checkout', hash),
        repoState: (): Promise<RepoState> => t.invoke('repo:state'),
        conflictTakeSide: (file: string, side: 'ours' | 'theirs'): Promise<void> => t.invoke('conflict:side', file, side),
        markResolved: (files: string[]): Promise<void> => t.invoke('conflict:resolved', files),
        readConflictFile: (file: string): Promise<string | null> => t.invoke('conflict:read', file),
        conflictVersions: (file: string): Promise<ConflictVersions> => t.invoke('conflict:versions', file),
        saveResolvedFile: (file: string, content: string): Promise<void> => t.invoke('conflict:save', file, content),
        continueMerge: (): Promise<void> => t.invoke('merge:continue'),
        abortMerge: (): Promise<void> => t.invoke('merge:abort'),
        rebaseAbort: (): Promise<void> => t.invoke('rebase:abort'),
        rebaseContinue: (): Promise<RebaseContinueResult> => t.invoke('rebase:continue'),
        rebasePlan: (ref: string, repoPath?: string): Promise<CommitNode[]> => t.invoke('rebase:plan', ref, repoPath),
        rebaseStart: (baseRef: string, entries: RebaseEntry[], repoPath?: string): Promise<RebaseOutcome> =>
            t.invoke('rebase:start', baseRef, entries, repoPath),
        squashPlan: (target: string): Promise<SquashPlan> => t.invoke('squash:plan', target),
        squashCommits: (base: string, message: string): Promise<string> => t.invoke('squash:run', base, message),
        reflog: (limit?: number): Promise<ReflogEntry[]> => t.invoke('reflog:list', limit),
        restoreReflog: (ref: string): Promise<string> => t.invoke('reflog:restore', ref),
        cherryPick: (hash: string): Promise<void> => t.invoke('commit:cherryPick', hash),
        cherryPickCheck: (hash: string, target: string): Promise<MergeCheck> => t.invoke('commit:cherryPickCheck', hash, target),
        cherryPickContinue: (): Promise<void> => t.invoke('cherryPick:continue'),
        cherryPickAbort: (): Promise<void> => t.invoke('cherryPick:abort'),
        resetTo: (target: string, mode: 'soft' | 'mixed' | 'hard'): Promise<void> => t.invoke('ref:reset', target, mode),
        commitFileDiff: (hash: string, file: string, context?: number, ignoreWhitespace?: boolean): Promise<DiffLine[]> =>
            t.invoke('file:commitDiff', hash, file, context, ignoreWhitespace),
        getCommitFileDiffWithMeta: (hash: string, file: string, context?: number, ignoreWhitespace?: boolean): Promise<CommitFileDiff> =>
            t.invoke('file:commitDiffWithMeta', hash, file, context, ignoreWhitespace),
        getCommitImageVersion: (hash: string, file: string): Promise<GitImage | null> => t.invoke('file:commitImage', hash, file),
        fileContent: (file: string, staged: boolean): Promise<FileContent> => t.invoke('file:content', file, staged),
        commitFileContent: (hash: string, file: string): Promise<FileContent> => t.invoke('file:commitContent', hash, file),
        stashFileContent: (hash: string, file: string): Promise<FileContent> => t.invoke('stash:fileContent', hash, file),
        markdownImage: (mdFile: string, src: string, commitHash?: string | null, stashHash?: string | null): Promise<GitImage | null> =>
            t.invoke('markdown:image', mdFile, src, commitHash ?? null, stashHash ?? null),
        listFiles: (commitHash?: string): Promise<string[]> => t.invoke('file:list', commitHash),
        listIgnored: (repoPath?: string): Promise<string[]> => t.invoke('file:listIgnored', repoPath),
        listIgnoredFolder: (folder: string, repoPath?: string): Promise<string[]> => t.invoke('file:listIgnoredFolder', folder, repoPath),
        getIgnoreSource: (file: string, repoPath?: string): Promise<IgnoreSource | null> => t.invoke('file:ignoreSource', file, repoPath),
        addIgnoreRule: (rule: string, repoPath?: string): Promise<IgnoreRuleResult> => t.invoke('file:addIgnoreRule', rule, repoPath),

        diff: (file: string, staged: boolean, context?: number, ignoreWhitespace?: boolean): Promise<DiffLine[]> =>
            t.invoke('file:diff', file, staged, context, ignoreWhitespace),
        diffMeta: (file: string, staged: boolean): Promise<{ binary: boolean; image: boolean }> => t.invoke('file:diffMeta', file, staged),
        imageVersion: (file: string, source: 'workdir' | 'index' | 'head'): Promise<GitImage | null> =>
            t.invoke('file:image', file, source),
        stage: (paths: string[]): Promise<void> => t.invoke('file:stage', paths),
        stageAll: (repoPath?: string): Promise<void> => t.invoke('file:stageAll', repoPath),
        unstage: (paths: string[]): Promise<void> => t.invoke('file:unstage', paths),
        unstageAll: (): Promise<void> => t.invoke('file:unstageAll'),
        discardFiles: (entries: DiscardEntry[]): Promise<void> => t.invoke('file:discard', entries),
        discardUnstaged: (): Promise<void> => t.invoke('file:discardUnstaged'),

        commitWithAmend: (msg: string, amend: boolean, repoPath?: string): Promise<string> =>
            t.invoke('commit:message', msg, amend, repoPath),
        undoPeek: (repoPath?: string): Promise<UndoPreview | null> => t.invoke('git:undoPeek', repoPath ?? null),
        undoById: (id: number, repoPath?: string): Promise<string> => t.invoke('git:undo', id, repoPath ?? null),

        branches: (): Promise<{ local: BranchInfo[]; remote: BranchInfo[] }> => t.invoke('branch:list'),
        branchesCached: (): Promise<{ local: BranchInfo[]; remote: BranchInfo[] } | null> => t.invoke('branch:cached'),
        soloFiles: (branch: string, limit?: number): Promise<string[]> => t.invoke('branch:soloFiles', branch, limit),
        createBranch: (
            name: string,
            checkout: boolean,
            startPoint?: string,
            localChanges?: LocalChangesMode
        ): Promise<StashReapplyResult> => t.invoke('branch:create', name, checkout, startPoint, localChanges),
        checkout: (ref: string, localChanges?: LocalChangesMode): Promise<StashReapplyResult> =>
            t.invoke('branch:checkout', ref, localChanges),
        checkoutRemote: (ref: string, localChanges?: LocalChangesMode): Promise<StashReapplyResult> =>
            t.invoke('branch:checkoutRemote', ref, localChanges),
        deleteBranch: (name: string): Promise<void> => t.invoke('branch:delete', name),
        deleteRemoteBranch: (ref: string): Promise<string> => t.invoke('branch:remoteDelete', ref),
        mergeCheckConflicts: (source: string, target: string): Promise<MergeCheck> => t.invoke('branch:mergeCheck', source, target),
        mergeInto: (source: string, target: string): Promise<string> => t.invoke('branch:mergeInto', source, target),
        pushBranch: (name: string, force = false): Promise<string> => t.invoke('branch:push', name, force),
        pullBranch: (name: string): Promise<string> => t.invoke('branch:pull', name),

        fetch: (): Promise<string> => t.invoke('remote:fetch'),
        push: (force = false, repoPath?: string): Promise<string> => t.invoke('remote:push', Boolean(force), repoPath),
        pull: (rebase = false): Promise<string> => t.invoke('remote:pull', Boolean(rebase)),
        hasRemote: (): Promise<boolean> => t.invoke('remote:has'),

        stashes: (): Promise<StashEntry[]> => t.invoke('stash:list'),
        createStash: (message: string): Promise<void> => t.invoke('stash:create', message),
        applyStash: (index: number, pop: boolean): Promise<StashApplyResult> => t.invoke('stash:apply', index, pop),
        dropStash: (index: number): Promise<void> => t.invoke('stash:drop', index),
        stashFiles: (hash: string): Promise<CommitFile[]> => t.invoke('stash:files', hash),
        stashFileDiff: (hash: string, file: string, context?: number, ignoreWhitespace?: boolean): Promise<DiffLine[]> =>
            t.invoke('stash:fileDiff', hash, file, context, ignoreWhitespace),
        stashFileMeta: (hash: string, file: string): Promise<DiffMeta> => t.invoke('stash:fileMeta', hash, file),
        stashImageVersion: (hash: string, file: string): Promise<GitImage | null> => t.invoke('stash:imageVersion', hash, file),

        tags: (): Promise<{ name: string; hash: string }[]> => t.invoke('tag:list'),
        createTag: (name: string, hash?: string | null, message?: string): Promise<void> =>
            t.invoke('tag:create', name, hash ?? null, message),
        deleteTag: (name: string): Promise<void> => t.invoke('tag:delete', name),
        pushTag: (name: string): Promise<string> => t.invoke('tag:pushOne', name),
        remoteTags: (): Promise<string[]> => t.invoke('tag:remoteList'),
        deleteRemoteTag: (name: string): Promise<string> => t.invoke('tag:remoteDelete', name),

        remotesFull: (): Promise<{ name: string; url: string }[]> => t.invoke('remote:listFull'),
        addRemote: (name: string, url: string): Promise<void> => t.invoke('remote:addNew', name, url),
        setRemoteUrl: (name: string, url: string): Promise<void> => t.invoke('remote:setUrl', name, url),
        testRemoteUrl: (url: string): Promise<RemoteTestResult> => t.invoke('remote:testUrl', url),

        rawPatch: (file: string, staged: boolean): Promise<string> => t.invoke('patch:raw', file, staged),
        stageHunks: (file: string, stagedView: boolean, hunks: number[], reverse: boolean): Promise<void> =>
            t.invoke('patch:stageHunks', file, stagedView, hunks, reverse),

        fileHistory: (file: string): Promise<FileHistoryEntry[]> => t.invoke('file:history', file),
        fileDiffToWorktree: (hash: string, file: string): Promise<DiffLine[]> => t.invoke('file:diffWorktree', hash, file),
        blame: (file: string, rev?: string): Promise<BlameLine[]> => t.invoke('file:blame', file, rev ?? null),

        recentList: (): Promise<string[]> => t.invoke('recent:list'),
        recentAdd: (p: string): Promise<boolean> => t.invoke('recent:add', p),

        clientLog: (level: 'info' | 'warn' | 'error', message: string): void => t.send('app:log', level, message),

        /**
         * App zoom/font scale is Electron page zoom, never CSS `zoom`: xterm computes mouse positions from `getBoundingClientRect()` while
         * its cell metrics come from canvas measurements, so a CSS zoom on `<html>` would scale one but not the other and every mouse
         * report would drift. Page zoom keeps both in the same CSS-pixel space.
         */
        setZoomFactor: (factor: number): void => t.setZoomFactor(factor),

        onRepoChanged: (callback: (repoPath: string, source: RepoChangeSource) => void): (() => void) => t.on('repo:changed', callback),

        ai: {
            getConfig: (): Promise<AiConfig> => t.invoke('ai:getConfig'),
            saveConfig: (cfg: AiConfig): Promise<void> => t.invoke('ai:saveConfig', cfg),
            test: (provider: AiProvider, token: string, modelId: string): Promise<AiTestResult> =>
                t.invoke('ai:test', provider, token, modelId),
            generateCommitMessage: (scope: AiContextScope = 'staged', repoPath?: string): Promise<string> =>
                t.invoke('ai:generateCommitMessage', scope, repoPath),
            listModels: (provider: AiProvider, token: string): Promise<GoModel[]> => t.invoke('ai:listModels', provider, token),
            cancelGenerate: (repoPath?: string): Promise<boolean> => t.invoke('ai:cancelGenerate', repoPath),
        },

        auth: {
            getConfig: (): Promise<AuthConfig> => t.invoke('auth:getConfig'),
            saveConfig: (cfg: AuthConfig): Promise<AuthConfig> => t.invoke('auth:saveConfig', cfg),
            sshList: (): Promise<SshKeyInfo[]> => t.invoke('auth:ssh:list'),
            sshGenerate: (name: string, comment: string, passphrase: string): Promise<SshKeyInfo> =>
                t.invoke('auth:ssh:generate', name, comment, passphrase),
            sshTest: (keyPath: string): Promise<SshTestResult> => t.invoke('auth:ssh:test', keyPath),
            sshDelete: (keyPath: string): Promise<SshKeyInfo[]> => t.invoke('auth:ssh:delete', keyPath),
            openSshDir: (): Promise<string> => t.invoke('auth:ssh:openDir'),
            githubStatus: (): Promise<GithubUser | null> => t.invoke('auth:github:status'),
            githubRefresh: (): Promise<GithubUser | null> => t.invoke('auth:github:refresh'),
            githubVerify: (token: string): Promise<GithubUser> => t.invoke('auth:github:verify', token),
            openGithubTokenPage: (): Promise<void> => t.invoke('auth:github:openTokenPage'),
        },
    }
}

export type Api = ReturnType<typeof createApi>
