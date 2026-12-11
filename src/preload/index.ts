import { contextBridge, ipcRenderer, webFrame } from 'electron'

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
} from '@shared/types'

async function call<T>(channel: string, ...args: unknown[]): Promise<T> {
    const res = await ipcRenderer.invoke(channel, ...args)
    if (res && typeof res === 'object' && '__error' in res) throw new Error((res as { __error: string }).__error)
    return res as T
}

const api = {
    pickAndOpen: (): Promise<PickRepoResult | null> => call('repo:pickAndOpen'),
    pickDirectory: (): Promise<string | null> => call('repo:pickDir'),
    clone: (url: string, parent?: string, folderName?: string): Promise<RepoStatus | null> => call('repo:clone', url, parent, folderName),
    openPath: (dir: string): Promise<RepoStatus> => call('repo:openPath', dir),
    initRepo: (dir: string): Promise<RepoStatus> => call('repo:init', dir),
    setActiveRepo: (dir: string): Promise<void> => call('repo:setActive', dir),
    closeRepo: (dir?: string): Promise<boolean> => call('repo:close', dir),
    openTerminal: (dir: string): Promise<void> => call('app:openTerminal', dir),
    terminalCreate: (id: string, dir: string, cols: number, rows: number, shell: TerminalShell): Promise<boolean> =>
        call('terminal:create', id, dir, cols, rows, shell),
    terminalWrite: (id: string, data: string): Promise<boolean> => call('terminal:write', id, data),
    terminalResize: (id: string, cols: number, rows: number): Promise<boolean> => call('terminal:resize', id, cols, rows),
    terminalDispose: (id: string): Promise<boolean> => call('terminal:dispose', id),
    terminalDisposeRepo: (dir: string): Promise<number> => call('terminal:disposeRepo', dir),
    terminalDisposeAll: (): Promise<number> => call('terminal:disposeAll'),
    terminalAvailable: (): Promise<boolean> => call('terminal:available'),
    terminalShell: (shell: TerminalShell): Promise<string> => call('terminal:shell', shell),
    onTerminalData: (callback: (payload: TerminalData) => void): (() => void) => {
        const listener = (_event: Electron.IpcRendererEvent, payload: TerminalData) => callback(payload)
        ipcRenderer.on('terminal:data', listener)
        return () => ipcRenderer.removeListener('terminal:data', listener)
    },
    onTerminalExit: (callback: (payload: TerminalExit) => void): (() => void) => {
        const listener = (_event: Electron.IpcRendererEvent, payload: TerminalExit) => callback(payload)
        ipcRenderer.on('terminal:exit', listener)
        return () => ipcRenderer.removeListener('terminal:exit', listener)
    },
    openExternal: (url: string): Promise<void> => call('app:openExternal', url),
    openInFolder: (dir: string): Promise<void> => call('app:openInFolder', dir),
    openInVSCode: (dir: string): Promise<void> => call('app:openInVSCode', dir),
    openInKiro: (dir: string): Promise<void> => call('app:openInKiro', dir),
    openFileInEditor: (target: EditorTarget, repoPath: string, file: string): Promise<void> =>
        call('app:openFileInEditor', target, repoPath, file),
    openFileInBrowser: (repoPath: string, file: string): Promise<void> => call('app:openFileInBrowser', repoPath, file),
    revealInFolder: (repoPath: string, file: string): Promise<void> => call('app:revealInFolder', repoPath, file),
    getOpenInTargets: (dir: string): Promise<OpenInTargets> => call('app:getOpenInTargets', dir),
    openInRider: (dir: string): Promise<void> => call('app:openInRider', dir),
    openInVisualStudio: (dir: string): Promise<void> => call('app:openInVisualStudio', dir),
    getVersion: (): Promise<string> => call('app:getVersion'),
    clipboardHasImage: (): Promise<boolean> => call('app:clipboardHasImage'),
    getStatusAccelerators: (): Promise<boolean> => call('app:getStatusAccelerators'),
    setStatusAccelerators: (enabled: boolean): Promise<boolean> => call('app:setStatusAccelerators', enabled),
    getWorktreeWatcher: (): Promise<boolean> => call('app:getWorktreeWatcher'),
    setWorktreeWatcher: (enabled: boolean): Promise<boolean> => call('app:setWorktreeWatcher', enabled),
    // Windows only: GPU rendering, applied on the next launch.
    getHardwareAcceleration: (): Promise<boolean> => call('app:getHardwareAcceleration'),
    setHardwareAcceleration: (enabled: boolean): Promise<boolean> => call('app:setHardwareAcceleration', enabled),
    getLastCloneRoot: (): Promise<string> => call('app:getLastCloneRoot'),
    updateCanAuto: (): Promise<boolean> => call('update:canAuto'),
    /** `tag` is the release the update check found; the Tauri app downloads that release's feed, Electron's updater finds it itself. */
    updateDownload: (tag?: string): Promise<string> => call('update:download', tag),
    updateInstall: (): Promise<boolean> => call('update:install'),
    openReleasePage: (url: string): Promise<void> => call('update:openRelease', url),
    onUpdateProgress: (callback: (progress: UpdateProgress) => void): (() => void) => {
        const listener = (_event: Electron.IpcRendererEvent, progress: UpdateProgress) => callback(progress)
        ipcRenderer.on('update:progress', listener)
        return () => ipcRenderer.removeListener('update:progress', listener)
    },
    onUpdateDownloaded: (callback: (payload: { version: string }) => void): (() => void) => {
        const listener = (_event: Electron.IpcRendererEvent, payload: { version: string }) => callback(payload)
        ipcRenderer.on('update:downloaded', listener)
        return () => ipcRenderer.removeListener('update:downloaded', listener)
    },
    onUpdateError: (callback: (message: string) => void): (() => void) => {
        const listener = (_event: Electron.IpcRendererEvent, message: string) => callback(message)
        ipcRenderer.on('update:error', listener)
        return () => ipcRenderer.removeListener('update:error', listener)
    },
    onChangelogOpen: (callback: () => void): (() => void) => {
        const listener = () => callback()
        ipcRenderer.on('changelog:open', listener)
        return () => ipcRenderer.removeListener('changelog:open', listener)
    },
    status: (): Promise<RepoStatus> => call('repo:status'),
    log: (limit?: number): Promise<CommitNode[]> => call('repo:log', limit),
    logCached: (limit?: number): Promise<CommitNode[] | null> => call('repo:logCached', limit),
    logPage: (offset: number, limit: number): Promise<CommitNode[]> => call('repo:logPage', offset, limit),
    logSolo: (branch: string, limit?: number): Promise<CommitNode[]> => call('repo:logSolo', branch, limit),
    logSoloPage: (branch: string, offset: number, limit: number): Promise<CommitNode[]> => call('repo:logSoloPage', branch, offset, limit),
    commitDetails: (hash: string): Promise<CommitDetails> => call('commit:details', hash),
    commitBody: (hash: string, repoPath?: string): Promise<string | null> => call('commit:body', hash, repoPath),
    revertCommit: (hash: string): Promise<void> => call('commit:revert', hash),
    checkoutCommit: (hash: string): Promise<void> => call('commit:checkout', hash),
    repoState: (): Promise<RepoState> => call('repo:state'),
    conflictTakeSide: (file: string, side: 'ours' | 'theirs'): Promise<void> => call('conflict:side', file, side),
    markResolved: (files: string[]): Promise<void> => call('conflict:resolved', files),
    readConflictFile: (file: string): Promise<string | null> => call('conflict:read', file),
    conflictVersions: (file: string): Promise<ConflictVersions> => call('conflict:versions', file),
    saveResolvedFile: (file: string, content: string): Promise<void> => call('conflict:save', file, content),
    continueMerge: (): Promise<void> => call('merge:continue'),
    abortMerge: (): Promise<void> => call('merge:abort'),
    rebaseAbort: (): Promise<void> => call('rebase:abort'),
    rebaseContinue: (): Promise<RebaseContinueResult> => call('rebase:continue'),
    rebasePlan: (ref: string, repoPath?: string): Promise<CommitNode[]> => call('rebase:plan', ref, repoPath),
    rebaseStart: (baseRef: string, entries: RebaseEntry[], repoPath?: string): Promise<RebaseOutcome> =>
        call('rebase:start', baseRef, entries, repoPath),
    squashPlan: (target: string): Promise<SquashPlan> => call('squash:plan', target),
    squashCommits: (base: string, message: string): Promise<string> => call('squash:run', base, message),
    reflog: (limit?: number): Promise<ReflogEntry[]> => call('reflog:list', limit),
    restoreReflog: (ref: string): Promise<string> => call('reflog:restore', ref),
    cherryPick: (hash: string): Promise<void> => call('commit:cherryPick', hash),
    cherryPickCheck: (hash: string, target: string): Promise<MergeCheck> => call('commit:cherryPickCheck', hash, target),
    cherryPickContinue: (): Promise<void> => call('cherryPick:continue'),
    cherryPickAbort: (): Promise<void> => call('cherryPick:abort'),
    resetTo: (target: string, mode: 'soft' | 'mixed' | 'hard'): Promise<void> => call('ref:reset', target, mode),
    commitFileDiff: (hash: string, file: string, context?: number, ignoreWhitespace?: boolean): Promise<DiffLine[]> =>
        call('file:commitDiff', hash, file, context, ignoreWhitespace),
    getCommitFileDiffWithMeta: (hash: string, file: string, context?: number, ignoreWhitespace?: boolean): Promise<CommitFileDiff> =>
        call('file:commitDiffWithMeta', hash, file, context, ignoreWhitespace),
    getCommitImageVersion: (hash: string, file: string): Promise<GitImage | null> => call('file:commitImage', hash, file),
    fileContent: (file: string, staged: boolean): Promise<FileContent> => call('file:content', file, staged),
    commitFileContent: (hash: string, file: string): Promise<FileContent> => call('file:commitContent', hash, file),
    stashFileContent: (hash: string, file: string): Promise<FileContent> => call('stash:fileContent', hash, file),
    markdownImage: (mdFile: string, src: string, commitHash?: string | null, stashHash?: string | null): Promise<GitImage | null> =>
        call('markdown:image', mdFile, src, commitHash ?? null, stashHash ?? null),
    listFiles: (commitHash?: string): Promise<string[]> => call('file:list', commitHash),
    listIgnored: (repoPath?: string): Promise<string[]> => call('file:listIgnored', repoPath),
    listIgnoredFolder: (folder: string, repoPath?: string): Promise<string[]> => call('file:listIgnoredFolder', folder, repoPath),
    getIgnoreSource: (file: string, repoPath?: string): Promise<IgnoreSource | null> => call('file:ignoreSource', file, repoPath),
    addIgnoreRule: (rule: string, repoPath?: string): Promise<IgnoreRuleResult> => call('file:addIgnoreRule', rule, repoPath),

    diff: (file: string, staged: boolean, context?: number, ignoreWhitespace?: boolean): Promise<DiffLine[]> =>
        call('file:diff', file, staged, context, ignoreWhitespace),
    diffMeta: (file: string, staged: boolean): Promise<{ binary: boolean; image: boolean }> => call('file:diffMeta', file, staged),
    imageVersion: (file: string, source: 'workdir' | 'index' | 'head'): Promise<GitImage | null> => call('file:image', file, source),
    stage: (paths: string[]): Promise<void> => call('file:stage', paths),
    stageAll: (repoPath?: string): Promise<void> => call('file:stageAll', repoPath),
    unstage: (paths: string[]): Promise<void> => call('file:unstage', paths),
    unstageAll: (): Promise<void> => call('file:unstageAll'),
    discardFiles: (entries: DiscardEntry[]): Promise<void> => call('file:discard', entries),
    discardUnstaged: (): Promise<void> => call('file:discardUnstaged'),

    commitWithAmend: (msg: string, amend: boolean, repoPath?: string): Promise<string> => call('commit:message', msg, amend, repoPath),
    undoPeek: (repoPath?: string): Promise<UndoPreview | null> => call('git:undoPeek', repoPath ?? null),
    undoById: (id: number, repoPath?: string): Promise<string> => call('git:undo', id, repoPath ?? null),

    branches: (): Promise<{ local: BranchInfo[]; remote: BranchInfo[] }> => call('branch:list'),
    branchesCached: (): Promise<{ local: BranchInfo[]; remote: BranchInfo[] } | null> => call('branch:cached'),
    soloFiles: (branch: string, limit?: number): Promise<string[]> => call('branch:soloFiles', branch, limit),
    createBranch: (name: string, checkout: boolean, startPoint?: string, localChanges?: LocalChangesMode): Promise<StashReapplyResult> =>
        call('branch:create', name, checkout, startPoint, localChanges),
    checkout: (ref: string, localChanges?: LocalChangesMode): Promise<StashReapplyResult> =>
        call('branch:checkout', ref, localChanges),
    checkoutRemote: (ref: string, localChanges?: LocalChangesMode): Promise<StashReapplyResult> =>
        call('branch:checkoutRemote', ref, localChanges),
    deleteBranch: (name: string): Promise<void> => call('branch:delete', name),
    deleteRemoteBranch: (ref: string): Promise<string> => call('branch:remoteDelete', ref),
    mergeCheckConflicts: (source: string, target: string): Promise<MergeCheck> => call('branch:mergeCheck', source, target),
    mergeInto: (source: string, target: string): Promise<string> => call('branch:mergeInto', source, target),
    pushBranch: (name: string, force = false): Promise<string> => call('branch:push', name, force),
    pullBranch: (name: string): Promise<string> => call('branch:pull', name),

    fetch: (): Promise<string> => call('remote:fetch'),
    push: (force = false, repoPath?: string): Promise<string> => call('remote:push', Boolean(force), repoPath),
    pull: (rebase = false): Promise<string> => call('remote:pull', Boolean(rebase)),
    hasRemote: (): Promise<boolean> => call('remote:has'),

    stashes: (): Promise<StashEntry[]> => call('stash:list'),
    createStash: (message: string): Promise<void> => call('stash:create', message),
    applyStash: (index: number, pop: boolean): Promise<StashApplyResult> => call('stash:apply', index, pop),
    dropStash: (index: number): Promise<void> => call('stash:drop', index),
    stashFiles: (hash: string): Promise<CommitFile[]> => call('stash:files', hash),
    stashFileDiff: (hash: string, file: string, context?: number, ignoreWhitespace?: boolean): Promise<DiffLine[]> =>
        call('stash:fileDiff', hash, file, context, ignoreWhitespace),
    stashFileMeta: (hash: string, file: string): Promise<DiffMeta> => call('stash:fileMeta', hash, file),
    stashImageVersion: (hash: string, file: string): Promise<GitImage | null> => call('stash:imageVersion', hash, file),

    tags: (): Promise<{ name: string; hash: string }[]> => call('tag:list'),
    createTag: (name: string, hash?: string | null, message?: string): Promise<void> => call('tag:create', name, hash ?? null, message),
    deleteTag: (name: string): Promise<void> => call('tag:delete', name),
    pushTag: (name: string): Promise<string> => call('tag:pushOne', name),
    remoteTags: (): Promise<string[]> => call('tag:remoteList'),
    deleteRemoteTag: (name: string): Promise<string> => call('tag:remoteDelete', name),

    remotesFull: (): Promise<{ name: string; url: string }[]> => call('remote:listFull'),
    addRemote: (name: string, url: string): Promise<void> => call('remote:addNew', name, url),
    setRemoteUrl: (name: string, url: string): Promise<void> => call('remote:setUrl', name, url),
    testRemoteUrl: (url: string): Promise<RemoteTestResult> => call('remote:testUrl', url),

    rawPatch: (file: string, staged: boolean): Promise<string> => call('patch:raw', file, staged),
    stageHunks: (file: string, stagedView: boolean, hunks: number[], reverse: boolean): Promise<void> =>
        call('patch:stageHunks', file, stagedView, hunks, reverse),

    fileHistory: (file: string): Promise<FileHistoryEntry[]> => call('file:history', file),
    fileDiffToWorktree: (hash: string, file: string): Promise<DiffLine[]> => call('file:diffWorktree', hash, file),
    blame: (file: string, rev?: string): Promise<BlameLine[]> => call('file:blame', file, rev ?? null),

    recentList: (): Promise<string[]> => call('recent:list'),
    recentAdd: (p: string): Promise<boolean> => call('recent:add', p),

    clientLog: (level: 'info' | 'warn' | 'error', message: string): void => {
        ipcRenderer.send('app:log', level, message)
    },

    /**
     * App zoom/font scale is Electron page zoom, never CSS `zoom`: xterm computes mouse positions from `getBoundingClientRect()` while its
     * cell metrics come from canvas measurements, so a CSS zoom on `<html>` would scale one but not the other and every mouse report would
     * drift. Page zoom keeps both in the same CSS-pixel space.
     */
    setZoomFactor: (factor: number): void => webFrame.setZoomFactor(factor),

    onRepoChanged: (callback: (repoPath: string, source: RepoChangeSource) => void): (() => void) => {
        const listener = (_event: Electron.IpcRendererEvent, repoPath: string, source: RepoChangeSource) => callback(repoPath, source)
        ipcRenderer.on('repo:changed', listener)
        return () => ipcRenderer.removeListener('repo:changed', listener)
    },

    ai: {
        getConfig: (): Promise<AiConfig> => call('ai:getConfig'),
        saveConfig: (cfg: AiConfig): Promise<void> => call('ai:saveConfig', cfg),
        test: (provider: AiProvider, token: string, modelId: string): Promise<AiTestResult> => call('ai:test', provider, token, modelId),
        generateCommitMessage: (scope: AiContextScope = 'staged', repoPath?: string): Promise<string> =>
            call('ai:generateCommitMessage', scope, repoPath),
        listModels: (provider: AiProvider, token: string): Promise<GoModel[]> => call('ai:listModels', provider, token),
        cancelGenerate: (repoPath?: string): Promise<boolean> => call('ai:cancelGenerate', repoPath),
    },

    auth: {
        getConfig: (): Promise<AuthConfig> => call('auth:getConfig'),
        saveConfig: (cfg: AuthConfig): Promise<AuthConfig> => call('auth:saveConfig', cfg),
        sshList: (): Promise<SshKeyInfo[]> => call('auth:ssh:list'),
        sshGenerate: (name: string, comment: string, passphrase: string): Promise<SshKeyInfo> =>
            call('auth:ssh:generate', name, comment, passphrase),
        sshTest: (keyPath: string): Promise<SshTestResult> => call('auth:ssh:test', keyPath),
        sshDelete: (keyPath: string): Promise<SshKeyInfo[]> => call('auth:ssh:delete', keyPath),
        openSshDir: (): Promise<string> => call('auth:ssh:openDir'),
        githubStatus: (): Promise<GithubUser | null> => call('auth:github:status'),
        githubRefresh: (): Promise<GithubUser | null> => call('auth:github:refresh'),
        githubVerify: (token: string): Promise<GithubUser> => call('auth:github:verify', token),
        openGithubTokenPage: (): Promise<void> => call('auth:github:openTokenPage'),
    },
}

export type Api = typeof api

contextBridge.exposeInMainWorld('api', api)
