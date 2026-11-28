<script setup lang="ts">
    import { errorMessage } from '@shared/errors'
    import { computed, inject, onMounted, ref, useTemplateRef, watch, type Component } from 'vue'
    import TerminalSquare from '~icons/andrsrxn/terminal-square'
    import Folder from '~icons/catppuccin/folder'
    import Rider from '~icons/devicon/rider'
    import VisualStudio from '~icons/devicon/visualstudio'
    import VisualStudioCode from '~icons/devicon/vscode'
    import Archive from '~icons/lucide/archive'
    import ArrowDown from '~icons/lucide/arrow-down'
    import ArrowDownToLine from '~icons/lucide/arrow-down-to-line'
    import ArrowUp from '~icons/lucide/arrow-up'
    import ChevronLeft from '~icons/lucide/chevron-left'
    import ChevronRight from '~icons/lucide/chevron-right'
    import ExternalLink from '~icons/lucide/external-link'
    import FolderGit2 from '~icons/lucide/folder-git2'
    import FolderOpen from '~icons/lucide/folder-open'
    import GitBranch from '~icons/lucide/git-branch'
    import Globe2 from '~icons/lucide/globe2'
    import History from '~icons/lucide/history'
    import Keyboard from '~icons/lucide/keyboard'
    import Layers from '~icons/lucide/layers'
    import Palette from '~icons/lucide/palette'
    import PanelLeftClose from '~icons/lucide/panel-left-close'
    import PanelLeftOpen from '~icons/lucide/panel-left-open'
    import Search from '~icons/lucide/search'
    import Settings from '~icons/lucide/settings'
    import SlidersHorizontal from '~icons/lucide/sliders-horizontal'
    import Sparkles from '~icons/lucide/sparkles'
    import Trash2 from '~icons/lucide/trash-2'
    import Kiro from '~icons/thesvg-color/kiro'

    import BranchChip from './BranchChip.vue'

    import { useAiStore } from '../stores/ai'
    import { useRepoStore } from '../stores/repo'
    import { useSyncStore } from '../stores/sync'
    import { useUiStore, type AiCommitMode } from '../stores/ui'
    import { useUiTransientStore, type NotifyOptions, type ToastKind } from '../stores/uiTransient'
    import { useWorkspaceStore } from '../stores/workspace'
    import { resolveCheckoutMode } from '../utils/checkout'
    import { useModalA11y } from '../utils/modalA11y'
    import { fetchOpenInTargets, peekOpenInTargets } from '../utils/openIn'
    import { filterPaletteItems, splitLabelMatch, withOffsets } from '../utils/palette'
    import { SETTINGS_TABS, type SettingsTabKey } from '../utils/settingsTabs'
    import { formatCombo, formatComboMac, isMac } from '../utils/shortcuts'
    import { collectWorkspaceRepos, repoNameFromPath } from '../utils/workspaceRepos'

    import type { BranchInfo, OpenInTargets } from '@shared/types'

    const emit = defineEmits<{
        (e: 'close'): void
        (e: 'open-repo'): void
        (e: 'toggle-terminal'): void
        (e: 'kill-all-terminals'): void
        (e: 'create-stash'): void
    }>()

    const repoStore = useRepoStore()
    const uiTransient = useUiTransientStore()
    const syncStore = useSyncStore()
    const ui = useUiStore()
    const ai = useAiStore()
    const ws = useWorkspaceStore()
    const notify = inject<(m: string, t?: ToastKind, o?: NotifyOptions) => void>('notify', () => {})

    type Mode = 'commands' | 'repo' | 'branch' | 'workspace' | 'ai' | 'openin'
    const mode = ref<Mode>('commands')
    const search = ref('')
    const active = ref(0)
    const input = ref<HTMLInputElement | null>(null)
    const dialog = useTemplateRef<HTMLElement>('dialog')

    useModalA11y({
        active: () => true,
        container: dialog,
        initialFocus: input,
        onClose: () => {
            if (mode.value === 'commands') close()
            else backToCommands()
        },
    })
    /** Fallback branch list for the rare case the store hasn't loaded one for the active repo yet. */
    const fetchedLocal = ref<BranchInfo[] | null>(null)
    /** Availability of conditional Open-in targets for the repo the palette was opened on. */
    const openInTargets = ref<OpenInTargets | null>(null)
    const openInPath = ref<string | null>(null)

    /** Idle-state groups of the core commands; while searching they fold back into one Commands section. */
    type CommandGroup = 'Sync' | 'Go to' | 'Actions' | 'App'
    const COMMAND_GROUPS: CommandGroup[] = ['Sync', 'Go to', 'Actions', 'App']

    interface PaletteItem {
        id: string
        label: string
        /** Second line under the label: what the command does, or a repo's path. */
        description?: string
        /** Branch rows: tip hash plus ahead/behind its upstream, rendered as the second line. */
        branch?: { hash: string; ahead: number; behind: number }
        /** Short muted text at the row's end (the workspace that opens a repo). */
        hint?: string
        /** Canonical combo shown as key caps at the row's end. */
        shortcut?: string
        /** Opens a drill-in list instead of acting — the row ends in a chevron. */
        drill?: boolean
        group?: CommandGroup
        /** Marks the row that is already open/checked out — renders the green "Active" pill and icon. */
        current?: boolean
        /** Extra text folded into the filter match on top of `label` (e.g. a repo's full path). */
        search?: string
        icon: Component
        /** Accent color matching the equivalent UI button (sync buttons / AI modes). */
        accent?: 'green' | 'orange' | 'red' | 'blue' | 'purple'
        run: () => void
    }

    onMounted(() => {
        input.value?.focus()
        loadOpenInTargets()
    })

    // The active repo can change while the palette is open (Ctrl+W closes a tab above the busy gate) —
    // the flattened Open-in items must follow it.
    watch(
        () => repoStore.repo?.path,
        () => loadOpenInTargets()
    )

    /** Preloads Open-in availability for the active repo so the flattened items can show immediately. */
    function loadOpenInTargets() {
        const repoPath = repoStore.repo?.path
        if (!repoPath) return
        openInPath.value = repoPath
        openInTargets.value = peekOpenInTargets(repoPath)
        void fetchOpenInTargets(repoPath)
            .then(result => {
                if (openInPath.value === repoPath) openInTargets.value = result
            })
            .catch(() => {})
    }

    function close() {
        emit('close')
    }

    function enterMode(next: Mode) {
        mode.value = next
        search.value = ''
        active.value = 0
        input.value?.focus()
        if (next === 'branch') ensureBranches()
    }

    /** One-flight fetch of the local branch list, shared by branch mode and outermost search. */
    let fetchingBranches = false
    function ensureBranches() {
        if (!repoStore.repo || repoStore.branchList || fetchedLocal.value || fetchingBranches) return
        fetchingBranches = true
        void window.api
            .branches()
            .then(branches => (fetchedLocal.value = branches.local))
            .catch(() => {})
            .finally(() => (fetchingBranches = false))
    }

    // Outermost search needs branches too — fetch once on the first query, not on every palette open.
    watch(search, query => {
        if (mode.value === 'commands' && query.trim()) ensureBranches()
    })

    function backToCommands() {
        enterMode('commands')
    }

    /** Closes the palette, then runs a git action (busy overlay + toasts come from the action itself). */
    function execute(action: () => Promise<unknown>) {
        close()
        void action()
    }

    async function checkoutBranch(name: string) {
        close()
        const mode = await resolveCheckoutMode(name)
        if (!mode) return
        void (async () => {
            try {
                await uiTransient.withBusy(async () => {
                    await window.api.checkout(name, mode)
                    await repoStore.refresh()
                }, `Checking out ${name}…`)
                notify(`Checked out ${name}`, 'success')
            } catch (error) {
                notify(errorMessage(error), 'error')
            }
        })()
    }

    /**
     * Mirrors FilePanel's canGenerate — AI commands appear only when the AI button would be usable. (Committing/generating are busy-gated,
     * so the palette can't even open then.)
     */
    const aiCanRun = computed(
        () =>
            !!ai.configured && !!repoStore.repo && repoStore.repo.files.length > 0 && !repoStore.selectedCommit && !repoStore.selectedStash
    )

    /** Hands the AI run to FilePanel (which owns the message textarea + commit flow) as a one-shot mode request. */
    function requestAiRun(aiMode: AiCommitMode) {
        close()
        ui.aiRunRequest = aiMode
    }

    /** Switches workspace via the repo store (it owns the busy guard + switching splash), errors surface like WorkspaceButton's. */
    function switchWorkspace(name: string) {
        close()
        void (async () => {
            try {
                await repoStore.switchWorkspace(name)
            } catch (error) {
                notify(errorMessage(error), 'error')
            }
        })()
    }

    /**
     * Opens a repo that belongs to another workspace: `switchWorkspace` restores that workspace's whole session and lands on this repo. Not
     * wrapped in `withBusy` — `switchWorkspace` has its own busy guard and would silently no-op. A repo whose folder vanished fails
     * `openPath` inside the switch, so the focus check reports it instead of leaving the user on an unrelated repo.
     */
    function openRepoInWorkspace(workspace: string, repoPath: string) {
        close()
        void (async () => {
            try {
                await repoStore.switchWorkspace(workspace, repoPath)
                if (repoStore.tabs[repoStore.activeTab]?.path !== repoPath) {
                    notify(`${repoNameFromPath(repoPath)} could not be opened`, 'error')
                }
            } catch (error) {
                notify(errorMessage(error), 'error')
            }
        })()
    }

    /** Mirrors OpenInButton's error handling — close first, then open the active repo externally. */
    function openExternal(action: (repoPath: string) => Promise<unknown>) {
        const repoPath = repoStore.repo?.path
        if (!repoPath) return
        close()
        action(repoPath).catch((error: unknown) => notify(errorMessage(error), 'error'))
    }

    /** Core actions — Open-in targets and AI runs live in their own drill-in modes below. */
    const baseCommandItems = computed<PaletteItem[]>(() => {
        const items: PaletteItem[] = []
        if (repoStore.repo) {
            items.push(
                {
                    id: 'pull',
                    label: 'Pull',
                    description: 'Bring remote changes into this branch',
                    group: 'Sync',
                    shortcut: ui.getShortcut('pull'),
                    accent: 'blue',
                    icon: ArrowDown,
                    run: () => execute(() => syncStore.pull(repoStore.refreshWithTags)),
                },
                {
                    id: 'push',
                    label: 'Push',
                    description: 'Send local commits to the remote',
                    group: 'Sync',
                    shortcut: ui.getShortcut('push'),
                    accent: 'green',
                    icon: ArrowUp,
                    run: () => execute(() => syncStore.push(repoStore.refresh)),
                },
                {
                    id: 'fetch',
                    label: 'Fetch',
                    description: 'Update remote branches and tags',
                    group: 'Sync',
                    shortcut: ui.getShortcut('fetch'),
                    accent: 'orange',
                    icon: ArrowDownToLine,
                    run: () => execute(() => syncStore.fetch(repoStore.refreshWithTags)),
                }
            )
        }
        items.push(
            {
                id: 'repo',
                label: 'Repo…',
                description: ws.names.length > 1 ? 'Open a repository from any workspace' : 'Switch repository tab',
                group: 'Go to',
                drill: true,
                icon: FolderGit2,
                run: () => enterMode('repo'),
            },
            {
                id: 'branch',
                label: 'Branch…',
                description: 'Checkout a local branch',
                group: 'Go to',
                drill: true,
                icon: GitBranch,
                run: () => enterMode('branch'),
            },
            ...(ws.names.length > 1
                ? [
                      {
                          id: 'workspace',
                          label: 'Workspace…',
                          description: 'Switch to another workspace',
                          group: 'Go to',
                          drill: true,
                          icon: Layers,
                          run: () => enterMode('workspace'),
                      } satisfies PaletteItem,
                  ]
                : []),
            // Drill-in modes (like Repo…/Branch… above): no flattened Open-in/AI rows here.
            ...(repoStore.repo
                ? [
                      {
                          id: 'openin',
                          label: 'Open in…',
                          description: 'Open this repository in an external app',
                          group: 'Go to',
                          drill: true,
                          icon: ExternalLink,
                          run: () => enterMode('openin'),
                      } satisfies PaletteItem,
                  ]
                : []),
            ...(aiCanRun.value
                ? [
                      {
                          id: 'ai',
                          label: 'AI…',
                          description: 'Generate a commit message',
                          group: 'Actions',
                          drill: true,
                          icon: Sparkles,
                          run: () => enterMode('ai'),
                      } satisfies PaletteItem,
                  ]
                : []),
            {
                id: 'openRepo',
                label: 'Open repository',
                description: 'Pick a folder on disk',
                group: 'Actions',
                shortcut: ui.getShortcut('openRepo'),
                icon: FolderOpen,
                run: () => {
                    close()
                    emit('open-repo')
                },
            },
            // Mirrors the toolbar's Stashes button: offered only while there is something to stash.
            ...(repoStore.repo?.files.length
                ? [
                      {
                          id: 'stash',
                          label: 'Stash changes',
                          description: 'Save uncommitted work to a new stash',
                          group: 'Actions',
                          accent: 'purple',
                          icon: Archive,
                          run: () => {
                              close()
                              emit('create-stash')
                          },
                      } satisfies PaletteItem,
                  ]
                : []),
            ...(repoStore.repo
                ? [
                      {
                          id: 'reflog',
                          label: 'Reflog',
                          description: 'Recover lost history',
                          group: 'Actions',
                          icon: History,
                          run: () => {
                              close()
                              repoStore.reflogOpen = true
                          },
                      } satisfies PaletteItem,
                      {
                          id: 'terminal',
                          label: 'Terminal',
                          description: 'Open, or show/hide this repo’s shells',
                          group: 'Actions',
                          shortcut: ui.getShortcut('terminal'),
                          icon: TerminalSquare,
                          run: () => {
                              close()
                              emit('toggle-terminal')
                          },
                      } satisfies PaletteItem,
                      {
                          id: 'sidebarMini',
                          label: ui.sidebarMini ? 'Sidebar: expand' : 'Sidebar: collapse to mini',
                          description: ui.sidebarMini ? 'Bring back the full sidebar' : 'Shrink the sidebar to an icon rail',
                          group: 'Actions',
                          shortcut: 'Ctrl+B',
                          icon: ui.sidebarMini ? PanelLeftOpen : PanelLeftClose,
                          run: () => {
                              close()
                              ui.sidebarMini = !ui.sidebarMini
                          },
                      } satisfies PaletteItem,
                  ]
                : []),
            // Offered even with no repo open: shells of repos in another workspace are still running.
            {
                id: 'terminalKillAll',
                label: 'Terminal Kill All',
                description: 'End every shell of every repository',
                group: 'App',
                icon: Trash2,
                run: () => {
                    close()
                    emit('kill-all-terminals')
                },
            },
            {
                id: 'settings',
                label: 'Settings',
                description: SETTINGS_TABS.map(tab => tab.label).join(', '),
                group: 'App',
                shortcut: ui.getShortcut('settings'),
                icon: Settings,
                run: () => {
                    close()
                    repoStore.toolsOpen = true
                },
            }
        )
        return items
    })

    /** Repos open in ANY workspace, the current one first — picking a foreign one switches workspace and restores its session. */
    const repoItems = computed<PaletteItem[]>(() => {
        const crossWorkspace = ws.names.length > 1
        return collectWorkspaceRepos(ws.names, ws.active, ws.sessions, repoStore.tabs, repoStore.activeTab).map(entry => ({
            // The same repo can be listed once per workspace that opens it, so the row key is the pair. NUL is the
            // one byte that can never occur in a folder name on any platform, so no workspace/path
            // combination can collide (`:` would be legal in a Unix file name).
            id: `${entry.workspace}\u0000${entry.path}`,
            label: entry.name,
            description: entry.path,
            // The badge marks the repo that is genuinely open; the workspace name only earns its place once
            // there is more than one. Green, so it never reads as the teal of the row the cursor is on.
            current: entry.isActiveTab,
            hint: crossWorkspace ? entry.workspace : undefined,
            // A repo answers to its name (the label), its path, and — once there is more than one workspace —
            // the workspace that opens it. The space separator keeps a match from spanning the two fields.
            search: crossWorkspace ? `${entry.path} ${entry.workspace}` : entry.path,
            icon: FolderGit2,
            run: () => {
                if (!entry.isCurrentWorkspace) {
                    openRepoInWorkspace(entry.workspace, entry.path)
                    return
                }
                close()
                const index = repoStore.tabs.findIndex(tab => tab.path === entry.path)
                if (index >= 0 && index !== repoStore.activeTab) void repoStore.setActive(index)
            },
        }))
    })

    const branchItems = computed<PaletteItem[]>(() => {
        const local = (repoStore.branchList?.local ?? fetchedLocal.value ?? []).filter(branch => !branch.detached)
        // The checked-out branch leads the list so it is visible without searching; picking it is a no-op
        // (the palette closes) instead of a pointless checkout of the branch already on HEAD.
        const ordered = [...local.filter(branch => branch.current), ...local.filter(branch => !branch.current)]
        return ordered.map(branch => ({
            id: branch.name,
            label: branch.name,
            branch: { hash: branch.commitHash?.slice(0, 7) ?? '', ahead: branch.ahead ?? 0, behind: branch.behind ?? 0 },
            current: branch.current,
            icon: GitBranch,
            run: () => {
                if (branch.current) close()
                else checkoutBranch(branch.name)
            },
        }))
    })

    const workspaceItems = computed<PaletteItem[]>(() =>
        ws.names.map(name => ({
            id: name,
            label: name,
            current: name === ws.active,
            icon: Layers,
            run: () => {
                close()
                if (name !== ws.active) switchWorkspace(name)
            },
        }))
    )

    const aiItems = computed<PaletteItem[]>(() => [
        {
            id: 'aiGenerate',
            label: 'AI: Generate message',
            description: 'Fill in the message only',
            accent: 'green',
            icon: Sparkles,
            run: () => requestAiRun('off'),
        },
        {
            id: 'aiGenerateCommit',
            label: 'AI: Generate message & commit',
            description: 'Then commit right away',
            accent: 'orange',
            icon: Sparkles,
            run: () => requestAiRun('commit'),
        },
        {
            id: 'aiGenerateCommitPush',
            label: 'AI: Generate message & commit & push',
            description: 'Then commit and push to the remote',
            accent: 'red',
            icon: Sparkles,
            run: () => requestAiRun('commit-push'),
        },
    ])

    /** Per-tab icons matching the Settings modal's tab strip. */
    const SETTINGS_TAB_ICONS: Record<SettingsTabKey, Component> = {
        appearance: Palette,
        general: SlidersHorizontal,
        auth: Globe2,
        ai: Sparkles,
        terminal: TerminalSquare,
        shortcuts: Keyboard,
    }

    /**
     * The Settings modal's tabs by name — the flat, query-driven twin of its tab strip; picking one opens it on that tab. The `search` text
     * has each row answer to "setting(s)" as well (never rendered — matching only).
     */
    const settingsItems = computed<PaletteItem[]>(() =>
        SETTINGS_TABS.map(item => ({
            id: `settings:${item.key}`,
            label: item.label,
            description: 'Settings tab',
            search: 'settings',
            icon: SETTINGS_TAB_ICONS[item.key],
            run: () => {
                close()
                repoStore.toolsTab = item.key
                repoStore.toolsOpen = true
            },
        }))
    )

    /** Same options/conditions as OpenInButton, driven by the active repo path. */
    const openInItems = computed<PaletteItem[]>(() => {
        if (!repoStore.repo) return []
        const items: PaletteItem[] = [
            {
                id: 'openin-folder',
                label: 'Open in: Folder',
                icon: Folder,
                run: () => openExternal(path => window.api.openInFolder(path)),
            },
            {
                id: 'openin-terminal',
                label: 'Open in: Terminal',
                icon: TerminalSquare,
                run: () => openExternal(path => window.api.openTerminal(path)),
            },
            {
                id: 'openin-vscode',
                label: 'Open in: VS Code',
                icon: VisualStudioCode,
                run: () => openExternal(path => window.api.openInVSCode(path)),
            },
        ]
        if (openInTargets.value?.kiro) {
            items.push({
                id: 'openin-kiro',
                label: 'Open in: Kiro',
                icon: Kiro,
                run: () => openExternal(path => window.api.openInKiro(path)),
            })
        }
        if (openInTargets.value?.visualStudio) {
            items.push({
                id: 'openin-visualstudio',
                label: 'Open in: Visual Studio',
                icon: VisualStudio,
                run: () => openExternal(path => window.api.openInVisualStudio(path)),
            })
        }
        if (openInTargets.value?.rider) {
            items.push({
                id: 'openin-rider',
                label: 'Open in: Rider',
                icon: Rider,
                run: () => openExternal(path => window.api.openInRider(path)),
            })
        }
        return items
    })

    const items = computed<PaletteItem[]>(() =>
        mode.value === 'repo'
            ? repoItems.value
            : mode.value === 'branch'
              ? branchItems.value
              : mode.value === 'workspace'
                ? workspaceItems.value
                : mode.value === 'ai'
                  ? aiItems.value
                  : mode.value === 'openin'
                    ? openInItems.value
                    : []
    )

    /** Spotlight-style cap: the outermost level shows only the top hits, the full list stays in its drill-in mode. */
    const OUTER_HIT_LIMIT = 8

    /** Matching workspaces for the outermost level (only when there is more than one to switch between). */
    const matchedWorkspaces = computed(() => (ws.names.length > 1 ? filterPaletteItems(workspaceItems.value, search.value) : []))

    /** Like-style filter for the drill-in sub-modes: case-insensitive substring match on the label, plus any extra `search` text. */
    const subFiltered = computed(() => {
        const query = search.value.trim().toLowerCase()
        if (!query) return items.value
        return items.value.filter(item => item.label.toLowerCase().includes(query) || (item.search ?? '').toLowerCase().includes(query))
    })

    /** Top repo hits for the outermost level (capped). */
    const matchedRepos = computed(() => filterPaletteItems(repoItems.value, search.value).slice(0, OUTER_HIT_LIMIT))

    /** Top branch hits for the outermost level (capped). */
    const matchedBranches = computed(() => filterPaletteItems(branchItems.value, search.value).slice(0, OUTER_HIT_LIMIT))

    /** How many repo hits the outermost level hides behind the cap. */
    const hiddenRepoCount = computed(() => {
        if (mode.value !== 'commands' || !search.value.trim()) return 0
        return Math.max(0, filterPaletteItems(repoItems.value, search.value).length - matchedRepos.value.length)
    })

    /** How many branch hits the outermost level hides behind the cap. */
    const hiddenBranchCount = computed(() => {
        if (mode.value !== 'commands' || !search.value.trim()) return 0
        return Math.max(0, filterPaletteItems(branchItems.value, search.value).length - matchedBranches.value.length)
    })

    interface PaletteSection {
        title?: string
        items: PaletteItem[]
        /** Flat-list offset of this section's first row (for keyboard/mouse active tracking). */
        offset: number
    }

    /**
     * Sectioned view: idle commands mode splits the core actions into Sync / Go to / Actions / App. While searching they fold into one
     * Commands section, followed by the query-driven Open in / Repositories / Branches / Workspaces / AI / Settings sections (each stays
     * a drill-in mode too, like Repo…/Branch… — Settings is flat only). Sub-modes stay a single untitled list. Empty groups are dropped,
     * so the headers double as Spotlight-style group labels.
     */
    const sections = computed<PaletteSection[]>(() => {
        if (mode.value !== 'commands') return [{ items: subFiltered.value, offset: 0 }]
        const query = search.value
        const groups: { title: string; items: PaletteItem[] }[] = query.trim()
            ? [
                  { title: 'Commands', items: filterPaletteItems(baseCommandItems.value, query) },
                  { title: 'Open in', items: repoStore.repo ? filterPaletteItems(openInItems.value, query) : [] },
                  { title: 'Repositories', items: matchedRepos.value },
                  { title: 'Branches', items: matchedBranches.value },
                  { title: 'Workspaces', items: matchedWorkspaces.value },
                  { title: 'AI', items: aiCanRun.value ? filterPaletteItems(aiItems.value, query) : [] },
                  { title: 'Settings', items: filterPaletteItems(settingsItems.value, query) },
              ]
            : COMMAND_GROUPS.map(title => ({ title, items: baseCommandItems.value.filter(item => item.group === title) }))
        return withOffsets(groups.filter(group => group.items.length > 0))
    })

    /** Flat list for keyboard navigation — the section offsets map back into it. */
    const filtered = computed<PaletteItem[]>(() => {
        if (mode.value !== 'commands') return subFiltered.value
        return sections.value.flatMap(section => section.items)
    })

    watch(filtered, () => (active.value = 0))
    watch(active, () => document.querySelector('.palette-item.active')?.scrollIntoView({ block: 'nearest' }))

    const PLACEHOLDERS: Record<Mode, string> = {
        commands: 'Type a command, repo, or setting…',
        repo: ws.names.length > 1 ? 'Search repo or workspace…' : 'Search repo…',
        branch: 'Search branch…',
        workspace: 'Search workspace…',
        ai: 'Search AI command…',
        openin: 'Search app…',
    }
    const EMPTY_TEXTS: Record<Mode, string> = {
        commands: 'No matches found',
        repo: 'No matching repository',
        branch: 'No matching branch',
        workspace: 'No matching workspace',
        ai: 'No matching command',
        openin: 'No matching app',
    }
    const placeholder = computed(() => PLACEHOLDERS[mode.value])
    const emptyText = computed(() => EMPTY_TEXTS[mode.value])

    const CHIP: Record<Exclude<Mode, 'commands'>, { icon: Component; label: string }> = {
        repo: { icon: FolderGit2, label: 'Repo' },
        branch: { icon: GitBranch, label: 'Branch' },
        workspace: { icon: Layers, label: 'Workspace' },
        ai: { icon: Sparkles, label: 'AI' },
        openin: { icon: ExternalLink, label: 'Open in' },
    }

    /** Canonical combo → one key cap per key, in the platform's notation (`⌘` on macOS, like the Shortcuts modal). */
    function shortcutKeys(combo: string): string[] {
        return (isMac ? formatComboMac(combo) : formatCombo(combo)).split('+')
    }

    /** Each row's label split around the query (flat-list order), so the typed text can be highlighted. */
    const labelParts = computed(() =>
        filtered.value.map(item => splitLabelMatch(item.label, search.value) ?? { before: item.label, match: '', after: '' })
    )

    /** Enter opens a list rather than acting — the footer says so. */
    const activeIsDrill = computed(() => !!filtered.value[active.value]?.drill)

    /** Context strip: the branch Pull/Push act on (hidden on a detached HEAD, like the graph header's chip). */
    const currentBranch = computed(() => {
        const branch = repoStore.repo?.branch ?? ''
        return branch && branch !== 'HEAD (detached)' ? branch : ''
    })
    /** Repo tab session color for the branch chip, the same source as the graph header's copy. */
    const branchColor = computed(() => {
        const path = repoStore.tabs[repoStore.activeTab]?.path
        return (path && ui.repoTabColors[path]) || null
    })

    function move(delta: number) {
        if (!filtered.value.length) return
        active.value = (active.value + delta + filtered.value.length) % filtered.value.length
    }

    function onKey(event: KeyboardEvent) {
        if (event.key === 'ArrowDown') {
            event.preventDefault()
            event.stopPropagation()
            move(1)
        } else if (event.key === 'ArrowUp') {
            event.preventDefault()
            event.stopPropagation()
            move(-1)
        } else if (event.key === 'Enter') {
            event.preventDefault()
            event.stopPropagation()
            filtered.value[active.value]?.run()
        } else if (event.key === 'Backspace' && !search.value && mode.value !== 'commands') {
            event.preventDefault()
            event.stopPropagation()
            backToCommands()
        }
    }
</script>

<template>
    <div
        class="palette-overlay"
        @mousedown.self="close">
        <div
            ref="dialog"
            class="palette"
            role="dialog"
            aria-modal="true"
            aria-label="Command palette"
            tabindex="-1">
            <!-- What Pull/Push/Fetch act on: the active repo, its branch, the upstream drift and the workspace. -->
            <div
                v-if="repoStore.repo"
                class="palette-context">
                <span class="palette-context-repo">
                    <FolderGit2
                        width="12"
                        height="12" />
                    <span class="palette-context-name">{{ repoStore.repo.name }}</span>
                </span>
                <BranchChip
                    v-if="currentBranch"
                    :branch="currentBranch"
                    :color="branchColor"
                    compact />
                <span
                    v-if="repoStore.repo.tracking"
                    class="palette-context-sync"
                    :title="`Ahead/behind ${repoStore.repo.tracking}`">
                    <span :class="{ 'palette-up': repoStore.repo.ahead > 0 }">↑{{ repoStore.repo.ahead }}</span>
                    <span :class="{ 'palette-down': repoStore.repo.behind > 0 }">↓{{ repoStore.repo.behind }}</span>
                </span>
                <span
                    v-if="ws.names.length > 1"
                    class="palette-context-ws">
                    <Layers
                        width="11"
                        height="11" />
                    {{ ws.active }}
                </span>
            </div>
            <div class="palette-input-row">
                <button
                    v-if="mode !== 'commands'"
                    class="palette-chip"
                    title="Back to commands"
                    @mousedown.prevent
                    @click="backToCommands">
                    <ChevronLeft
                        class="palette-chip-back"
                        width="12"
                        height="12" />
                    <component
                        :is="CHIP[mode].icon"
                        width="12"
                        height="12" />
                    <span>{{ CHIP[mode].label }}</span>
                </button>
                <Search
                    v-else
                    class="palette-search-ic"
                    width="15"
                    height="15" />
                <input
                    ref="input"
                    v-model="search"
                    class="palette-input"
                    :placeholder="placeholder"
                    spellcheck="false"
                    @keydown="onKey" />
            </div>
            <div class="palette-list">
                <div
                    v-if="filtered.length === 0"
                    class="palette-empty">
                    {{ emptyText }}
                </div>
                <template
                    v-for="section in sections"
                    :key="section.title ?? 'all'">
                    <div
                        v-if="section.title && filtered.length > 0"
                        class="palette-section-header">
                        {{ section.title }}
                        <span class="palette-section-count">{{ section.items.length }}</span>
                    </div>
                    <button
                        v-for="(item, index) in section.items"
                        :key="item.id"
                        class="palette-item"
                        :class="[
                            { active: section.offset + index === active, current: item.current },
                            item.accent ? `accent-${item.accent}` : '',
                        ]"
                        :aria-current="item.current ? 'true' : undefined"
                        @mousemove="active = section.offset + index"
                        @click="item.run()">
                        <span class="palette-tile">
                            <component
                                :is="item.icon"
                                class="palette-ic"
                                width="15"
                                height="15" />
                        </span>
                        <span class="palette-text">
                            <span class="palette-label"
                                >{{ labelParts[section.offset + index]?.before
                                }}<mark
                                    v-if="labelParts[section.offset + index]?.match"
                                    class="palette-match"
                                    >{{ labelParts[section.offset + index]?.match }}</mark
                                >{{ labelParts[section.offset + index]?.after }}</span
                            >
                            <span
                                v-if="item.branch"
                                class="palette-desc">
                                <span class="palette-hash">{{ item.branch.hash }}</span>
                                <span
                                    v-if="item.branch.ahead"
                                    class="palette-up"
                                    >↑{{ item.branch.ahead }}</span
                                >
                                <span
                                    v-if="item.branch.behind"
                                    class="palette-down"
                                    >↓{{ item.branch.behind }}</span
                                >
                            </span>
                            <span
                                v-else-if="item.description"
                                class="palette-desc"
                                >{{ item.description }}</span
                            >
                        </span>
                        <span
                            v-if="item.current || item.hint || item.shortcut || item.drill"
                            class="palette-meta">
                            <span
                                v-if="item.current"
                                class="palette-badge"
                                >Active</span
                            >
                            <span
                                v-if="item.hint"
                                class="palette-hint"
                                >{{ item.hint }}</span
                            >
                            <span
                                v-if="item.shortcut"
                                class="palette-keys">
                                <kbd
                                    v-for="key in shortcutKeys(item.shortcut)"
                                    :key="key"
                                    >{{ key }}</kbd
                                >
                            </span>
                            <ChevronRight
                                v-if="item.drill"
                                class="palette-chev"
                                width="14"
                                height="14" />
                        </span>
                    </button>
                </template>
                <div
                    v-if="hiddenRepoCount > 0"
                    class="palette-more">
                    +{{ hiddenRepoCount }} more — enter Repo… to see all
                </div>
                <div
                    v-if="hiddenBranchCount > 0"
                    class="palette-more">
                    +{{ hiddenBranchCount }} more — enter Branch… to see all
                </div>
            </div>
            <div class="palette-footer">
                <span><kbd>↑</kbd><kbd>↓</kbd> navigate</span>
                <span><kbd>↵</kbd> {{ activeIsDrill ? 'open' : 'select' }}</span>
                <span v-if="mode !== 'commands'"><kbd>⌫</kbd> back</span>
                <span class="palette-footer-end"><kbd>Esc</kbd> {{ mode === 'commands' ? 'close' : 'back' }}</span>
            </div>
        </div>
    </div>
</template>
