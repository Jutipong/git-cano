export interface CommitNode {
    hash: string
    shortHash: string
    parents: string[]
    author: string
    authorEmail?: string
    date: string
    subject: string
    body?: string
    /** Presence marker from the log (`%<(1,trunc)%b`) — the body text itself is fetched lazily on expand. */
    hasBody?: boolean
    refs: string[]
    lane: number
}

export interface FileEntry {
    path: string
    staged: string
    unstaged: string
}

export interface RepoStatus {
    path: string
    name: string
    branch: string
    tracking: string | null
    ahead: number
    behind: number
    files: FileEntry[]
}

/** One path queued for discard — the caller already knows the status, so main can skip a whole `git status` spawn. */
export interface DiscardEntry {
    path: string
    untracked: boolean
}

/** Result of the open-folder picker — an existing repository, or a folder the user can initialize. */
export type PickRepoResult = { kind: 'opened'; status: RepoStatus } | { kind: 'needsInit'; dir: string }

export interface BranchInfo {
    name: string
    current: boolean
    detached?: boolean
    commitHash?: string
    ahead?: number
    behind?: number
}

/** What to do with uncommitted changes when checking out the new branch. */
export type LocalChangesMode = 'keep' | 'stash' | 'discard'

/** Which part of a repository changed — worktree-only changes take the cheap status refresh path. */
export type RepoChangeSource = 'git' | 'worktree'

/** Result of a branch create/switch that may stash local changes; `stashKept` means git could not reapply the stash cleanly. */
export interface StashReapplyResult {
    stashKept: boolean
}

/** Result of applying/popping a stash from the stash list — a conflicted pop keeps its entry. */
export interface StashApplyResult {
    conflicted: boolean
}

export interface DiffLine {
    type: 'add' | 'del' | 'ctx' | 'hunk' | 'meta'
    oldNo: number | null
    newNo: number | null
    text: string
}

export interface DiffMeta {
    binary: boolean
    image: boolean
}

/** One file of a commit for DiffView: the diff rows plus their meta, both read from a single `git show`. */
export interface CommitFileDiff {
    lines: DiffLine[]
    meta: DiffMeta
}

/** Full file content for read-only preview (markdown / JSON) — null content when missing. */
export interface FileContent {
    content: string | null
    binary: boolean
    tooLarge: boolean
}

/** The three unmerged stages of a conflicted file (`:1:` base, `:2:` ours, `:3:` theirs). */
export interface ConflictVersions {
    ours: string | null
    base: string | null
    theirs: string | null
    binary: boolean
}

export type GitignoreRuleKind = 'file' | 'extension' | 'directory'

export interface IgnoreRuleResult {
    rule: string
    /** False when `.gitignore` already listed the rule, so nothing was written. */
    added: boolean
}

/** The ignore rule behind one ignored path (`git check-ignore -v`). */
export interface IgnoreSource {
    /** Rule file: repo-relative, or absolute for the user's global excludes file. */
    source: string
    line: number
    pattern: string
}

export interface CommitFile {
    path: string
    status: string
    additions: number
    deletions: number
}

export interface CommitDetails {
    hash: string
    message: string
    author: string
    email: string
    date: string
    parents: string[]
    files: CommitFile[]
}

/** Raw image bytes + mime from the main process — the renderer turns them into a blob URL (no base64 duplication). */
export interface GitImage {
    mime: string
    data: Uint8Array
}

export interface StashEntry {
    index: number
    hash: string
    message: string
    date: string
}

/** Peek at the latest undoable action without consuming it (drives the Undo toast button). */
export interface UndoPreview {
    id: number
    label: string
}

/** One `HEAD@{n}` reflog entry — newest first, index 0 is the current tip. */
export interface ReflogEntry {
    index: number
    hash: string
    shortHash: string
    selector: string
    action: string
    message: string
    date: string
}

export interface RepoState {
    merging: boolean
    rebasing: boolean
    cherryPicking: boolean
    /** While merging: the branch (or short hash) being merged in — the "theirs" side. */
    mergeSource?: string | null
    /** While cherry-picking: short hash of the commit being picked — the "theirs" side. */
    cherryPickSource?: string | null
}

/** Result of a dry-run merge check (`git merge-tree --write-tree`). */
export interface MergeCheck {
    /** False when the installed git is too old for merge-tree --write-tree */
    supported: boolean
    /** Target can be fast-forwarded to source — no conflicts possible */
    fastForward: boolean
    /** Files that would conflict */
    conflicts: string[]
    /** Commits the merge brings in (`target..source`); only the branch merge check fills it */
    commits?: number
}

export type MergeMode = 'default' | 'ff-only' | 'no-ff'

export interface MenuItem {
    label: string
    action?: () => void
    danger?: boolean
    /** Teal accent (e.g. Solo) — mirrors danger, generic styling only */
    accent?: boolean
    icon?: string
    separatorBefore?: boolean
    /** Row tone (tinted icon circle, label colour on hover) for items that are neither danger nor accent. */
    tone?: 'green' | 'blue' | 'orange' | 'pink'
    /** Short muted text at the right edge; decorative, so screen readers skip it. */
    hint?: string
    /** Second line under the label (what the action does). */
    description?: string
    /** Small uppercase section label rendered above this item (replaces the separator). */
    section?: string
}

/** Identity row at the top of a generic context menu. */
export interface MenuHeaderInfo {
    title: string
    subtitle?: string
    icon: string
    tone?: 'green' | 'blue' | 'orange' | 'pink' | 'purple' | 'accent' | 'danger'
}

export interface OpenInTargets {
    /** Repo contains .NET solution/project files */
    csharp: boolean
    /** Path to Kiro.exe when Kiro IDE is installed */
    kiro: string | null
    /** Path to notepad++.exe (Windows) or Nextpad++.app (macOS) when installed */
    notepadpp: string | null
    /** Path to the Rider executable when Rider is installed */
    rider: string | null
    /** Path to devenv.exe when Visual Studio with the managed-desktop workload is installed */
    visualStudio: string | null
}

/** External editors that can open a single working-tree file (also from commit/stash views). */
export type EditorTarget = 'default' | 'vscode' | 'rider' | 'kiro' | 'notepadpp'

export type RebaseCommand = 'pick' | 'reword' | 'squash' | 'fixup' | 'drop' | 'edit'

export interface RebaseEntry {
    command: RebaseCommand
    hash: string
    message?: string
}

export interface RebaseOutcome {
    completed: boolean
    message: string
}

/** Result of an interactive-rebase Continue — false while conflicts still block the rebase. */
export interface RebaseContinueResult {
    completed: boolean
    /** True when completion journaled an Undo entry (interactive rebase); false for a pull-rebase. */
    undoable: boolean
}

export interface SquashPlan {
    base: string
    target: string
    commits: CommitNode[]
    defaultMessage: string
    dirty: boolean
    /** Combined change of the commits being folded (`git diff --shortstat base HEAD`). */
    stats: DiffStat
}

export interface DiffStat {
    files: number
    additions: number
    deletions: number
}

/** A commit in one file's history with that file's line counts — null when git reports a binary change. */
export interface FileHistoryEntry extends CommitNode {
    additions: number | null
    deletions: number | null
}

export interface BlameLine {
    hash: string
    author: string
    date: string
    lineNumber: number
    content: string
    /** Commit subject (`summary` in porcelain) — absent for uncommitted lines. */
    summary?: string
}

/** 'none' disables all AI features. */
export type AiProvider = 'opencode-go' | 'openrouter' | 'none'

/** Which working-tree changes to include as AI context: staged only, or everything. */
export type AiContextScope = 'staged' | 'all'

export interface AiProviderConfig {
    token: string
    modelId: string
    models: GoModel[]
}

export interface AiConfig {
    provider: AiProvider
    opencodeGo: AiProviderConfig
    openrouter: AiProviderConfig
    /** Extra user instructions appended to the commit-message system prompt (VS Code-style). */
    commitInstructions: string
}

export interface AiTestResult {
    ok: boolean
    message: string
}

export interface GoModel {
    id: string
    name: string
    /** Free-tier model (Go catalog free lineup or zero-price OpenRouter) — shows a Free badge. */
    free?: boolean
}

export interface RemoteTestResult {
    ok: boolean
    message: string
}

export interface AuthConfig {
    githubToken: string
    sshKeyPath: string
}

export interface SshKeyInfo {
    name: string
    publicKeyPath: string
    privateKeyPath: string
    publicKey: string
    fingerprint: string
    active: boolean
}

export interface SshTestResult {
    ok: boolean
    message: string
}

export interface GithubUser {
    login: string
    name: string
    email: string
    avatarUrl: string
    htmlUrl: string
    bio: string
    publicRepos: number
    followers: number
}

/** Progress pushed from the main process while electron-updater downloads (Setup .exe only). */
export interface UpdateProgress {
    percent: number
    bytesPerSecond: number
    transferred: number
    total: number
}

/** Which shell a new terminal spawns — the Terminal settings tab owns the choice. */
export type TerminalShell = 'cmd' | 'powershell' | 'pwsh'

/** Payload pushed to the renderer on `terminal:data` — one shell output chunk for a terminal. */
export interface TerminalData {
    /** Identifies the shell inside its repo — a repo may hold several (see `terminalId` on create). */
    terminalId: string
    repoPath: string
    data: string
}

/** Payload pushed to the renderer on `terminal:exit` — that shell ended. */
export interface TerminalExit {
    terminalId: string
    repoPath: string
    exitCode: number
    signal?: number
}
