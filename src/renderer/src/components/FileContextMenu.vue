<script setup lang="ts">
    import { errorMessage } from '@shared/errors'
    import { computed, inject, nextTick, onBeforeUnmount, onMounted, ref, watch, type FunctionalComponent } from 'vue'
    import Rider from '~icons/devicon/rider'
    import VisualStudioCode from '~icons/devicon/vscode'
    import ChevronRight from '~icons/lucide/chevron-right'
    import Copy from '~icons/lucide/copy'
    import Eye from '~icons/lucide/eye'
    import EyeOff from '~icons/lucide/eye-off'
    import File from '~icons/lucide/file'
    import Files from '~icons/lucide/files'
    import Folder from '~icons/codicon/folder'
    import Globe from '~icons/lucide/globe'
    import History from '~icons/lucide/history'
    import ScanSearch from '~icons/lucide/scan-search'
    import NotepadPlusPlus from '~icons/selfhst/notepad-plus-plus'
    import Kiro from '~icons/thesvg-color/kiro'
    import FileText from '~icons/withicons-suite/file-text'

    import { useMenuKeyboard } from '../utils/menuKeyboard'
    import { editorTargetOptions, fetchOpenInTargets, peekOpenInTargets } from '../utils/openIn'
    import { isBrowserPreviewPath, isPreviewablePath } from '../utils/preview'
    import { isMac } from '../utils/shortcuts'
    import MenuHeader from './MenuHeader.vue'

    import type { ToastKind } from '../stores/uiTransient'
    import type { EditorTarget, IgnoreSource, OpenInTargets } from '@shared/types'

    export interface FileMenuState {
        x: number
        y: number
        path: string
        directory?: boolean
        untracked?: boolean
        deleted?: boolean
        /** Listed by "Show ignored": the menu explains the rule instead of offering to add one. */
        ignored?: boolean
        /** False while viewing a commit's files — ignore rules only make sense for the worktree. */
        workdir?: boolean
        /** The worktree file is gone (staged or unstaged deletion), so there is nothing to open. */
        missingFromWorktree?: boolean
        /** Repo whose .gitignore receives the rule, pinned when the menu opened. */
        repoPath?: string
    }

    const props = defineProps<{
        menu: FileMenuState | null
        refresh: () => Promise<unknown>
    }>()
    const emit = defineEmits<{
        (e: 'close'): void
        (e: 'show-history', path: string): void
        (e: 'show-blame', path: string): void
        (e: 'show-preview', path: string): void
    }>()
    const notify = inject<(m: string, t?: ToastKind) => void>('notify', () => {})
    const root = ref<HTMLElement | null>(null)
    // Menu (≤340px) + gap + submenu (236px) must fit to the right, else the submenu flips left.
    const submenuLeft = computed(() => (props.menu?.x ?? 0) > window.innerWidth - 600)
    const submenuOpen = ref(false)

    function close() {
        submenuOpen.value = false
        emit('close')
    }

    function focusSubmenuTrigger() {
        void nextTick(() => root.value?.querySelector<HTMLElement>('.file-context-menu-wrap > .has-sub')?.focus())
    }

    function focusSubmenuFirst() {
        void nextTick(() => root.value?.querySelector<HTMLElement>('.file-context-menu-sub button')?.focus())
    }

    useMenuKeyboard({
        active: () => !!props.menu,
        container: root,
        onClose: close,
        onEscape: () => {
            if (!submenuOpen.value) return false
            submenuOpen.value = false
            focusSubmenuTrigger()
            return true
        },
        onArrowRight: item => {
            if (!item.classList.contains('has-sub')) return false
            submenuOpen.value = true
            focusSubmenuFirst()
            return true
        },
        onArrowLeft: () => {
            if (!submenuOpen.value) return false
            submenuOpen.value = false
            focusSubmenuTrigger()
            return true
        },
    })

    watch(
        () => props.menu,
        current => {
            if (!current) submenuOpen.value = false
        }
    )

    const fileName = computed(() => props.menu?.path.split('/').pop() ?? '')
    const fileExtension = computed(() => {
        const path = props.menu?.path ?? ''
        const name = path.split('/').pop() ?? ''
        const dot = name.lastIndexOf('.')
        return dot > 0 && dot < name.length - 1 ? `.${name.slice(dot + 1)}` : null
    })

    /** Read-only preview supports rendered markdown and pretty-printed JSON. */
    const isPreviewable = computed(() => {
        if (!props.menu || props.menu.directory || props.menu.deleted) return false
        return isPreviewablePath(props.menu.path)
    })

    const EDITOR_ICONS: Record<EditorTarget, FunctionalComponent> = {
        default: FileText,
        vscode: VisualStudioCode,
        rider: Rider,
        kiro: Kiro,
        notepadpp: NotepadPlusPlus,
    }
    const editorTargets = ref<OpenInTargets | null>(null)
    const editorOptions = computed(() => editorTargetOptions(editorTargets.value))
    const canOpenInEditor = computed(() => !!props.menu?.repoPath && !props.menu.directory && !props.menu.missingFromWorktree)
    /** HTML opens in the OS browser, so it needs the same "file exists in the worktree" gate as the editor entries. */
    const canOpenInBrowser = computed(() => canOpenInEditor.value && isBrowserPreviewPath(props.menu?.path ?? ''))

    watch(
        () => props.menu,
        menu => {
            if (!menu?.repoPath) {
                editorTargets.value = null
                return
            }
            const repoPath = menu.repoPath
            editorTargets.value = peekOpenInTargets(repoPath)
            void fetchOpenInTargets(repoPath)
                .then(result => {
                    if (props.menu?.repoPath === repoPath) editorTargets.value = result
                })
                .catch(() => {})
        },
        { immediate: true }
    )

    /** `undefined` while loading, `null` when no rule matches the path itself. */
    const ignoreSource = ref<IgnoreSource | null | undefined>(undefined)
    const ignoreSourceText = computed(() => {
        const rule = ignoreSource.value
        if (rule === undefined) return 'Looking up the rule…'
        if (rule === null) return 'No rule matches this folder itself, only the files inside it.'
        return `${rule.pattern} (${rule.source}, line ${rule.line})`
    })

    watch(
        () => props.menu,
        menu => {
            ignoreSource.value = undefined
            if (!menu?.ignored || !menu.repoPath) return
            window.api
                .getIgnoreSource(menu.path, menu.repoPath)
                .then(result => {
                    if (props.menu === menu) ignoreSource.value = result
                })
                .catch(error => notify(errorMessage(error), 'error'))
        },
        { immediate: true }
    )

    function openIgnoreSource() {
        const menu = props.menu
        const rule = ignoreSource.value
        if (!menu?.repoPath || !rule) return
        emit('close')
        window.api.openFileInEditor('default', menu.repoPath, rule.source).catch(error => notify(errorMessage(error), 'error'))
    }

    function onDocMouseDown(event: MouseEvent) {
        if (props.menu && root.value && !root.value.contains(event.target as Node)) close()
    }

    onMounted(() => document.addEventListener('mousedown', onDocMouseDown))
    onBeforeUnmount(() => document.removeEventListener('mousedown', onDocMouseDown))

    /** Header subtitle: the folder the entry lives in. */
    const parentFolder = computed(() => {
        const path = props.menu?.path ?? ''
        const slash = path.lastIndexOf('/')
        return slash > 0 ? path.slice(0, slash) : 'Repository root'
    })

    /** A folder opens itself; a file is revealed (selected) in its containing folder. */
    const folderActionLabel = computed(() =>
        props.menu?.directory ? 'Open folder' : isMac ? 'Reveal in Finder' : 'Show in Explorer'
    )
    /** A deleted file is no longer on disk, so there is nothing to reveal or open. */
    const canShowFolderAction = computed(() => !!props.menu?.repoPath && !props.menu.deleted && !props.menu.missingFromWorktree)

    function menuStyle() {
        const menu = props.menu
        if (!menu) return {}
        // Header + section labels ≈ 110px, rows 30px, the Open in strip ≈ 44px.
        const rows =
            3 +
            (canShowFolderAction.value ? 1 : 0) +
            (isPreviewable.value ? 1 : 0) +
            (canOpenInBrowser.value ? 1 : 0) +
            (menu.workdir && !menu.deleted ? 1 : 0)
        const estimatedHeight = 110 + rows * 30 + (canOpenInEditor.value ? 44 : 0) + (menu.ignored ? 90 : 0)
        return {
            left: `${Math.max(8, Math.min(menu.x, window.innerWidth - 350))}px`,
            top: `${Math.max(8, Math.min(menu.y, window.innerHeight - estimatedHeight))}px`,
        }
    }

    function act(kind: 'history' | 'blame' | 'preview') {
        const menu = props.menu
        if (!menu || menu.directory) return
        if (kind === 'history' && menu.untracked) return
        if (kind === 'blame' && (menu.untracked || menu.deleted)) return
        if (kind === 'preview' && menu.deleted) return
        emit('close')
        if (kind === 'history') emit('show-history', menu.path)
        else if (kind === 'blame') emit('show-blame', menu.path)
        else emit('show-preview', menu.path)
    }

    function openInEditor(target: EditorTarget) {
        const menu = props.menu
        if (!menu?.repoPath) return
        emit('close')
        window.api.openFileInEditor(target, menu.repoPath, menu.path).catch(error => notify(errorMessage(error), 'error'))
    }

    function openInBrowser() {
        const menu = props.menu
        if (!menu?.repoPath) return
        emit('close')
        window.api.openFileInBrowser(menu.repoPath, menu.path).catch(error => notify(errorMessage(error), 'error'))
    }

    function openFolderOrReveal() {
        const menu = props.menu
        if (!menu?.repoPath) return
        emit('close')
        const request = menu.directory
            ? window.api.openInFolder(`${menu.repoPath}/${menu.path}`)
            : window.api.revealInFolder(menu.repoPath, menu.path)
        request.catch(error => notify(errorMessage(error), 'error'))
    }

    async function addIgnoreRule(rule: string) {
        const menu = props.menu
        if (!menu) return
        emit('close')
        try {
            const { added } = await window.api.addIgnoreRule(rule, menu.repoPath)
            await props.refresh()
            if (added) notify(`Added ${rule} to .gitignore. Tracked files remain tracked.`, 'success')
            else notify(`${rule} is already in .gitignore. Tracked files and ! rules can still show it.`, 'warning')
        } catch (error) {
            notify(errorMessage(error), 'error')
        }
    }

    function copyName() {
        const menu = props.menu
        if (!menu) return
        const name = menu.path.split('/').pop() || menu.path
        emit('close')
        navigator.clipboard
            .writeText(name)
            .then(() => notify(menu.directory ? 'Folder name copied' : 'File name copied', 'success'))
            .catch(() => notify('Copy failed', 'error'))
    }
</script>

<template>
    <div
        v-if="menu"
        ref="root"
        class="file-context-menu ctx-menu"
        role="menu"
        :class="{ 'submenu-left': submenuLeft }"
        :style="menuStyle()">
        <MenuHeader
            :tone="menu.directory ? 'blue' : undefined"
            :title="fileName"
            :subtitle="parentFolder">
            <Folder
                v-if="menu.directory"
                width="15"
                height="15" />
            <File
                v-else
                width="15"
                height="15" />
        </MenuHeader>
        <button
            v-if="canShowFolderAction"
            class="file-context-menu-item ctx-item blue"
            @click="openFolderOrReveal()">
            <Folder
                class="ctx-ic"
                width="14"
                height="14" />
            <span class="ctx-text">{{ folderActionLabel }}</span>
        </button>
        <div class="ctx-label">Inspect</div>
        <button
            class="file-context-menu-item ctx-item blue"
            :disabled="menu.directory || menu.untracked"
            :title="menu.untracked ? 'Untracked files have no git history yet' : menu.directory ? 'Choose a file to view history' : ''"
            @click="act('history')">
            <History
                class="ctx-ic"
                width="14"
                height="14" />
            <span class="ctx-text">View history</span>
        </button>
        <button
            class="file-context-menu-item ctx-item blue"
            :disabled="menu.directory || menu.untracked || menu.deleted"
            :title="
                menu.deleted
                    ? 'Deleted files cannot be blamed (no longer in working tree)'
                    : menu.untracked
                      ? 'Untracked files have no git history yet'
                      : menu.directory
                        ? 'Choose a file to view blame'
                        : ''
            "
            @click="act('blame')">
            <ScanSearch
                class="ctx-ic"
                width="14"
                height="14" />
            <span class="ctx-text">Blame</span>
        </button>
        <button
            v-if="isPreviewable"
            class="file-context-menu-item ctx-item blue"
            :disabled="menu.directory || menu.deleted"
            :title="menu.deleted ? 'Deleted files cannot be previewed (no longer in working tree)' : ''"
            @click="act('preview')">
            <Eye
                class="ctx-ic"
                width="14"
                height="14" />
            <span class="ctx-text">Preview</span>
        </button>
        <button
            v-if="canOpenInBrowser"
            class="file-context-menu-item ctx-item blue"
            :title="menu.workdir ? '' : 'Open current working-tree file in the browser'"
            @click="openInBrowser()">
            <Globe
                class="ctx-ic"
                width="14"
                height="14" />
            <span class="ctx-text">Open in browser</span>
        </button>
        <template v-if="canOpenInEditor">
            <div class="ctx-sep" />
            <div class="ctx-strip">
                <span class="ctx-strip-label">Open in</span>
                <button
                    v-for="option in editorOptions"
                    :key="option.target"
                    class="file-context-menu-item ctx-strip-btn"
                    :data-editor="option.target"
                    :aria-label="`Open in ${option.label}`"
                    :title="menu.workdir ? `Open in ${option.label}` : `Open current working-tree file in ${option.label}`"
                    @click="openInEditor(option.target)">
                    <component
                        :is="EDITOR_ICONS[option.target]"
                        width="16"
                        height="16" />
                </button>
            </div>
        </template>
        <div class="ctx-sep" />
        <template v-if="menu.ignored">
            <div class="ctx-label">Ignored by</div>
            <span class="ctx-note">{{ ignoreSourceText }}</span>
            <button
                class="file-context-menu-item ctx-item"
                :disabled="!ignoreSource"
                @click="openIgnoreSource()">
                <FileText
                    class="ctx-ic"
                    width="14"
                    height="14" />
                <span class="ctx-text">Open rule file</span>
            </button>
            <div class="ctx-sep" />
        </template>
        <div
            v-if="menu.workdir && !menu.deleted && !menu.ignored"
            class="file-context-menu-wrap ctx-wrap"
            :class="{ 'keyboard-open': submenuOpen }">
            <button
                class="file-context-menu-item ctx-item has-sub"
                type="button"
                aria-haspopup="menu"
                :aria-expanded="submenuOpen">
                <EyeOff
                    class="ctx-ic"
                    width="14"
                    height="14" />
                <span class="ctx-text">Add to .gitignore</span>
                <ChevronRight
                    class="ctx-chev"
                    width="13"
                    height="13" />
            </button>
            <div
                class="file-context-menu-sub ctx-sub"
                role="menu"
                aria-label="Ignore options">
                <button
                    v-if="!menu.directory"
                    class="file-context-menu-item ctx-item has-desc"
                    @click="addIgnoreRule(menu.path)">
                    <File
                        class="ctx-ic"
                        width="14"
                        height="14" />
                    <span class="ctx-text">
                        {{ fileName }}
                        <span class="ctx-desc">This file only</span>
                    </span>
                </button>
                <button
                    v-if="!menu.directory && fileExtension"
                    class="file-context-menu-item ctx-item has-desc"
                    @click="addIgnoreRule(`*${fileExtension}`)">
                    <Files
                        class="ctx-ic"
                        width="14"
                        height="14" />
                    <span class="ctx-text">
                        *{{ fileExtension }}
                        <span class="ctx-desc">Every {{ fileExtension }} file in the repo</span>
                    </span>
                </button>
                <button
                    v-if="menu.directory"
                    class="file-context-menu-item ctx-item has-desc"
                    @click="addIgnoreRule(`${menu.path}/`)">
                    <Folder
                        class="ctx-ic"
                        width="14"
                        height="14" />
                    <span class="ctx-text">
                        {{ menu.path }}/
                        <span class="ctx-desc">Everything in this folder</span>
                    </span>
                </button>
                <span
                    v-if="!menu.directory"
                    class="ctx-note">
                    Tracked files are not untracked automatically.
                </span>
            </div>
        </div>
        <button
            class="file-context-menu-item ctx-item"
            @click="copyName()">
            <Copy
                class="ctx-ic"
                width="14"
                height="14" />
            <span class="ctx-text">{{ menu.directory ? 'Copy folder name' : 'Copy file name' }}</span>
        </button>
    </div>
</template>
