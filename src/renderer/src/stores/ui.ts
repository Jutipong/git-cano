import { defineStore } from 'pinia'
import { computed, ref, watchEffect } from 'vue'

import {
    SHORTCUT_DEFAULTS,
    SHORTCUT_PLATFORMS,
    currentPlatform,
    isMac,
    isValidSyncCombo,
    type CustomShortcutId,
    type ShortcutOverrideMap,
    type ShortcutPlatform,
} from '../utils/shortcuts'
import { DEFAULT_LANE_PALETTE, type LanePaletteId } from '../utils/lanePalettes'
import { defaultTerminalFontFamily } from '../utils/terminalFont'
import {
    DEFAULT_TERMINAL_BACKGROUND,
    DEFAULT_TERMINAL_BACKGROUND_COLOR,
    isHexColor,
    isTerminalBackgroundScheme,
    type TerminalBackgroundScheme,
} from '../utils/terminalSchemes'
import { loadNativeFont } from '../utils/nativeFonts'
import { buildUiFontFamily } from '../utils/uiFont'

import type { LocalChangesMode, TerminalShell } from '@shared/types'

export type Theme = 'dark' | 'light' | 'dark-modern' | 'light-retro' | 'win9x-opencode' | 'win9x-dark'

export type AiCommitMode = 'off' | 'commit' | 'commit-push'

// Green and pink lead (product pick); the first row is vivid, the second soft/neutral. The original seven
// keep their hex so tabs colored before the palette grew still show as picked.
export const REPO_TAB_COLOR_OPTIONS = [
    { value: 'green', label: 'Green', hex: '#32d74b' },
    { value: 'pink', label: 'Pink', hex: '#ff2d92' },
    { value: 'blue', label: 'Blue', hex: '#0a84ff' },
    { value: 'orange', label: 'Orange', hex: '#ff9f0a' },
    { value: 'purple', label: 'Purple', hex: '#bf5af2' },
    { value: 'teal', label: 'Teal', hex: '#00c7be' },
    { value: 'yellow', label: 'Yellow', hex: '#ffd60a' },
    { value: 'red', label: 'Red', hex: '#ff3b30' },
    { value: 'lime', label: 'Lime', hex: '#a3e635' },
    { value: 'rose', label: 'Rose', hex: '#ff8fab' },
    { value: 'sky', label: 'Sky', hex: '#5ac8fa' },
    { value: 'coral', label: 'Coral', hex: '#ff7a45' },
    { value: 'indigo', label: 'Indigo', hex: '#5e5ce6' },
    { value: 'lavender', label: 'Lavender', hex: '#c3a6ff' },
    { value: 'brown', label: 'Brown', hex: '#ac8e68' },
    { value: 'gray', label: 'Gray', hex: '#8e8e93' },
] as const

export type CommitColumn = 'author' | 'hash' | 'date'

export const COMMIT_COLUMN_DEFAULTS: Record<CommitColumn, boolean> = {
    author: true,
    hash: false,
    date: true,
}

export const DEFAULT_THEME: Theme = 'dark'

export type DiffViewMode = 'split' | 'inline' | 'compare'
export const DEFAULT_DIFF_VIEW_MODE: DiffViewMode = 'compare'

export const DEFAULT_SHOW_ENTIRE_FILE = false

export type FileViewMode = 'tree' | 'flat'
export const DEFAULT_FILE_VIEW_MODE: FileViewMode = 'tree'

/** The four sidebar list cards, in render order. */
export type SidebarSectionKey = 'local' | 'remote' | 'tags' | 'stashes'
/** CSS floor of an expanded sidebar card (`.sidebar > .sidebar-section.grow` min-height). */
export const SIDEBAR_SECTION_MIN_HEIGHT = 72

/** Auto-refresh interval options, in minutes. */
export const REFRESH_INTERVAL_OPTIONS = [3, 5, 10, 15, 20, 24, 30]
export const DEFAULT_REFRESH_INTERVAL = 5

/** Update-check interval options, in hours. 0 = off (manual check only). */
export const UPDATE_CHECK_HOURS_OPTIONS = [0, 1, 2, 4, 6, 12, 24]
export const DEFAULT_UPDATE_CHECK_HOURS = 2

/** Toast auto-dismiss options, in seconds. */
export const TOAST_DURATION_OPTIONS = [5, 10, 20, 30, 40, 50, 60]
export const DEFAULT_TOAST_DURATION_SEC = 10

/** App-wide UI font size options (applied via CSS zoom relative to the base size). */
export const FONT_SIZE_OPTIONS = [12, 13, 14, 15, 16]
export const DEFAULT_FONT_SIZE = 14

/** Terminal text size options — its own scale, decoupled from the UI font size above. */
export const TERMINAL_FONT_SIZE_OPTIONS = [10, 11, 12, 13, 14, 15, 16, 18, 20]
export const DEFAULT_TERMINAL_FONT_SIZE = 14
/** First shipped default — migrated to DEFAULT_TERMINAL_FONT_SIZE on load. */
const LEGACY_TERMINAL_FONT_SIZE = 13

/**
 * Tabs a single repo may hold at once (Settings → Terminal → Tabs). Each tab is its own shell process, so this stays a short list — the
 * default is the historical cap.
 */
export const TERMINAL_MAX_TABS_OPTIONS = [4, 6, 8, 10]
export const DEFAULT_TERMINAL_MAX_TABS = 4

/**
 * Terminal font family, per platform. Windows: Consolas leads (inbox on every Windows) with Leelawadee UI for the Thai glyphs it lacks.
 * macOS: SF Mono (ships with the OS dev tools) then Menlo (always present) with Thonburi for Thai. Persisted; blank resets to default.
 */
export const DEFAULT_TERMINAL_FONT_FAMILY = defaultTerminalFontFamily(isMac)
/** First shipped default — one Windows stack on every platform; macOS migrates to the SF Mono stack on load. */
const LEGACY_TERMINAL_FONT_FAMILY = "'Consolas', 'Leelawadee UI', monospace"
/**
 * Preset chips in Settings → Terminal → Text (each keeps the Thai fallback when applied), grouped by family so the variants sit next to
 * each other. The Nerd Font entries use the family name the font file itself declares (`nameID 1`), which CoreText and DirectWrite both
 * resolve. Only grid-safe icon cuts are listed: Nerd Fonts' `NFM` variants fit a 1-cell grid, and Microsoft's native `Cascadia Code NF` is
 * metrics-compatible with its own mono metrics — the Nerd Fonts `NF` builds paint icons up to ~1.9 cells wide over the neighbouring cell
 * and break terminal columns (anyone who still wants `NF` can type it into the custom field). Cascadia Mono is folded into its NF cut
 * because xterm draws per cell and never forms ligatures, so the NF face covers it plus the icons. OpenMono Nerd is OpenMono's terminal
 * cut: every glyph, icons included, is one cell wide (plain OpenMono draws some symbols two cells wide).
 */
export const TERMINAL_FONT_PRESET_GROUPS = [
    { label: 'System', presets: ['Consolas', 'Cascadia Code NF'] },
    { label: 'Maple Mono', presets: ['Maple Mono', 'Maple Mono NFM'] },
    { label: 'JetBrains Mono', presets: ['JetBrains Mono', 'JetBrainsMono NFM'] },
    { label: 'OpenMono', presets: ['OpenMono Nerd'] },
] as const

/** Flat list of every preset, in display order. */
export const TERMINAL_FONT_FAMILY_PRESETS = TERMINAL_FONT_PRESET_GROUPS.flatMap(group => group.presets)

/** Overall UI zoom options, in percent. Composes with font size around the base scale. */
export const ZOOM_OPTIONS = [70, 80, 90, 100, 110, 125, 140, 150]
export const DEFAULT_ZOOM = 100

/** Code viewer font size (Blame / File History diff) — adjustable with Ctrl+wheel. */
export const CODE_FONT_SIZE_MIN = 9
export const CODE_FONT_SIZE_MAX = 20
export const DEFAULT_CODE_FONT_SIZE = 14
/** First shipped default — migrated to DEFAULT_CODE_FONT_SIZE on load. */
const LEGACY_CODE_FONT_SIZE = 11

export interface ThemeOption {
    value: Theme
    label: string
    description: string
    icon: 'moon' | 'sun'
    /** Settings groups dark themes on the top row, light themes below. */
    kind: 'dark' | 'light'
}

const themeOptions: ThemeOption[] = [
    { value: 'dark', label: 'Dark', description: 'Deep navy with vivid blue accents', icon: 'moon', kind: 'dark' },
    { value: 'dark-modern', label: 'Dark Modern', description: 'Deep black with VS Code accents', icon: 'moon', kind: 'dark' },
    { value: 'light', label: 'Light', description: 'Bright and clear', icon: 'sun', kind: 'light' },
    { value: 'light-retro', label: 'Light Retro', description: 'Mono paper with faded vintage accents', icon: 'sun', kind: 'light' },
    { value: 'win9x-opencode', label: 'Win9x', description: 'Win95 gray with raised bevels', icon: 'sun', kind: 'light' },
    { value: 'win9x-dark', label: 'Win9x Dark', description: 'Win95 bevels on navy-black', icon: 'moon', kind: 'dark' },
]

export const useUiStore = defineStore(
    'ui',
    () => {
        const theme = ref<Theme>(DEFAULT_THEME)
        watchEffect(() => {
            const savedTheme = theme.value as string
            if (
                savedTheme !== 'dark' &&
                savedTheme !== 'light' &&
                savedTheme !== 'dark-modern' &&
                savedTheme !== 'light-retro' &&
                savedTheme !== 'win9x-opencode' &&
                savedTheme !== 'win9x-dark'
            )
                theme.value = DEFAULT_THEME
        })
        const sidebarWidth = ref(300)
        /** Mini sidebar: a narrow icon rail with the full sidebar floating beside it on hover/click. */
        const sidebarMini = ref(false)
        const rightPanelWidth = ref(360)
        const summaryHeight = ref(140)
        /** Height (px) of the Changes panel's Ignored box. */
        const ignoredHeight = ref(160)
        /** Height (%) of the OUTPUT pane in ConflictView. */
        const conflictOutputHeight = ref(38)
        const fileViewMode = ref<FileViewMode>(DEFAULT_FILE_VIEW_MODE)
        const fileFilterMode = ref<'changed' | 'all'>('changed')
        const diffViewMode = ref<DiffViewMode>(DEFAULT_DIFF_VIEW_MODE)
        if (diffViewMode.value === ('hunk' as DiffViewMode)) diffViewMode.value = DEFAULT_DIFF_VIEW_MODE
        const showEntireFile = ref(DEFAULT_SHOW_ENTIRE_FILE)
        /** Hover gutter for per-line blame (lens tooltip) in DiffView. Off by default (opt-in). */
        const blameLens = ref(false)
        /** DiffView shows the `diff --git` and `@@` header rows (off by default; notices like truncation always stay). */
        const diffShowHeaders = ref(false)
        /** DiffView wraps long lines instead of scrolling them sideways. */
        const diffWrap = ref(false)
        /** DiffView loads diffs with `git diff -w` (hunk staging is off meanwhile — the patch would not match). */
        const diffIgnoreWhitespace = ref(false)
        const aiCommitMode = ref<AiCommitMode>('off')
        /**
         * One-shot AI run requested from the command palette ('off' | 'commit' | 'commit-push') — FilePanel consumes and clears it. Not
         * persisted.
         */
        const aiRunRequest = ref<AiCommitMode | null>(null)
        /** Push a newly created tag to origin (Create tag modal checkbox). */
        const tagPushToOrigin = ref(false)
        /** What to do with local changes on branch create/switch — remembered across sessions. */
        const localChangesMode = ref<LocalChangesMode>('stash')
        watchEffect(() => {
            if (!['keep', 'stash', 'discard'].includes(localChangesMode.value)) localChangesMode.value = 'stash'
        })
        const refreshInterval = ref(DEFAULT_REFRESH_INTERVAL)
        watchEffect(() => {
            if (!REFRESH_INTERVAL_OPTIONS.includes(refreshInterval.value)) refreshInterval.value = DEFAULT_REFRESH_INTERVAL
        })
        const updateCheckHours = ref(DEFAULT_UPDATE_CHECK_HOURS)
        /** App version seen on the previous launch. A mismatch on startup means the app was just updated. */
        const lastSeenVersion = ref('')
        watchEffect(() => {
            if (!UPDATE_CHECK_HOURS_OPTIONS.includes(updateCheckHours.value)) updateCheckHours.value = DEFAULT_UPDATE_CHECK_HOURS
        })
        const toastDurationSec = ref(DEFAULT_TOAST_DURATION_SEC)
        watchEffect(() => {
            if (!TOAST_DURATION_OPTIONS.includes(toastDurationSec.value)) toastDurationSec.value = DEFAULT_TOAST_DURATION_SEC
        })
        const fontSize = ref(DEFAULT_FONT_SIZE)
        watchEffect(() => {
            if (!FONT_SIZE_OPTIONS.includes(fontSize.value)) fontSize.value = DEFAULT_FONT_SIZE
        })
        const zoom = ref(DEFAULT_ZOOM)
        watchEffect(() => {
            if (!ZOOM_OPTIONS.includes(zoom.value)) zoom.value = DEFAULT_ZOOM
        })
        /**
         * Settings → Appearance → Font family: an interface font override, independent of the terminal's own pick. Blank keeps the theme's
         * default `--font-ui` stack (light-retro paints in mono); a picked family overrides the token on the document root.
         */
        const uiFontFamily = ref('')
        watchEffect(() => {
            const root = document.documentElement
            const family = uiFontFamily.value.trim()
            if (!family) root.style.removeProperty('--font-ui')
            else root.style.setProperty('--font-ui', buildUiFontFamily(family))
            // A user-installed face the webview cannot see by itself (Tauri on macOS); a no-op in Electron.
            if (family) void loadNativeFont(family)
        })
        // Terminal preferences: which shell new terminals spawn, and their own text size. Both are
        // persisted; the size is deliberately independent of `fontSize` (the UI scale above).
        const terminalFontSize = ref(DEFAULT_TERMINAL_FONT_SIZE)
        watchEffect(() => {
            if (!TERMINAL_FONT_SIZE_OPTIONS.includes(terminalFontSize.value)) terminalFontSize.value = DEFAULT_TERMINAL_FONT_SIZE
        })
        const terminalFontFamily = ref(DEFAULT_TERMINAL_FONT_FAMILY)
        watchEffect(() => {
            if (!terminalFontFamily.value.trim()) terminalFontFamily.value = DEFAULT_TERMINAL_FONT_FAMILY
        })
        const terminalShell = ref<TerminalShell>('pwsh')
        watchEffect(() => {
            const saved = terminalShell.value as string
            // PowerShell 7 is the default; legacy persisted values ('default' from older builds) and
            // anything unknown migrate to it. A machine without pwsh resolves to cmd at spawn time.
            if (saved !== 'cmd' && saved !== 'powershell' && saved !== 'pwsh') terminalShell.value = 'pwsh'
        })
        const terminalMaxTabs = ref(DEFAULT_TERMINAL_MAX_TABS)
        watchEffect(() => {
            if (!TERMINAL_MAX_TABS_OPTIONS.includes(terminalMaxTabs.value)) terminalMaxTabs.value = DEFAULT_TERMINAL_MAX_TABS
        })
        /**
         * Settings → Terminal → Full window: the terminal covers the whole window. The docked strip spans all three columns at the bottom
         * (`.terminal-docked-full`) and the expanded overlay spans all three columns and rises over the repo tab bar
         * (`.terminal-overlay-window`). Off (default) the strip floats over the Sidebar + Graph columns (`.terminal-docked-wide`) and the
         * overlay stays under the tab bar, clear of the right pane.
         */
        const terminalFullWidth = ref(false)
        /**
         * Settings → Terminal → Background: the body colour of the terminal itself (`theme` keeps the old look, `soft` steps one surface
         * lighter, `paper` is a fixed light body, `custom` takes `terminalBackgroundColor`). Only the four theme colours xterm accepts are
         * affected — the ANSI palette stays xterm's and `minimumContrastRatio` keeps text legible on a lighter body.
         */
        const terminalBackground = ref<TerminalBackgroundScheme>(DEFAULT_TERMINAL_BACKGROUND)
        watchEffect(() => {
            if (!isTerminalBackgroundScheme(terminalBackground.value)) terminalBackground.value = DEFAULT_TERMINAL_BACKGROUND
        })
        const terminalBackgroundColor = ref(DEFAULT_TERMINAL_BACKGROUND_COLOR)
        watchEffect(() => {
            if (!isHexColor(terminalBackgroundColor.value)) terminalBackgroundColor.value = DEFAULT_TERMINAL_BACKGROUND_COLOR
        })

        /** Header A− / A+ in the terminal panel — steps the terminal scale only. */
        function stepTerminalFontSize(direction: number) {
            const idx = TERMINAL_FONT_SIZE_OPTIONS.indexOf(terminalFontSize.value)
            terminalFontSize.value =
                TERMINAL_FONT_SIZE_OPTIONS[Math.min(TERMINAL_FONT_SIZE_OPTIONS.length - 1, Math.max(0, (idx < 0 ? 0 : idx) + direction))]
        }
        /** App zoom and UI font size both ride on Electron page zoom; keep the two factors separate. */
        const fontScale = computed(() => fontSize.value / DEFAULT_FONT_SIZE)
        const zoomScale = computed(() => zoom.value / DEFAULT_ZOOM)
        const codeFontSize = ref(DEFAULT_CODE_FONT_SIZE)
        const repoTabColors = ref<Record<string, string>>({})
        // migrate the first shipped default so existing persisted stores pick up the new default
        if (codeFontSize.value === LEGACY_CODE_FONT_SIZE) codeFontSize.value = DEFAULT_CODE_FONT_SIZE
        watchEffect(() => {
            if (codeFontSize.value < CODE_FONT_SIZE_MIN || codeFontSize.value > CODE_FONT_SIZE_MAX) {
                codeFontSize.value = DEFAULT_CODE_FONT_SIZE
            }
        })

        /** Ctrl+wheel zoom for code viewers — delta from the wheel event (+1 / -1). */
        function zoomCodeFontSize(delta: number) {
            codeFontSize.value = Math.min(CODE_FONT_SIZE_MAX, Math.max(CODE_FONT_SIZE_MIN, codeFontSize.value + delta))
        }

        /** Step through ZOOM_OPTIONS one slot (Ctrl+= / Ctrl+- / Ctrl+wheel). */
        function stepZoom(direction: number) {
            const idx = ZOOM_OPTIONS.indexOf(zoom.value)
            zoom.value = ZOOM_OPTIONS[Math.min(ZOOM_OPTIONS.length - 1, Math.max(0, idx + direction))]
        }
        const sidebarSections = ref<Record<'local' | 'tags' | 'remote' | 'stashes', boolean>>({
            local: true,
            tags: true,
            remote: true,
            stashes: true,
        })
        /**
         * Hand-set height of a sidebar card, keyed by repo path so every repo tab keeps its own layout. A missing entry leaves that card on
         * the automatic flex layout (expanded lists share the leftover space).
         */
        const sidebarSectionHeights = ref<Record<string, Partial<Record<SidebarSectionKey, number>>>>({})
        function setSidebarSectionHeight(repoPath: string, key: SidebarSectionKey, height: number | null) {
            const current = sidebarSectionHeights.value
            if (height === null) {
                const entry = current[repoPath]
                if (!entry || !(key in entry)) return
                const nextEntry = { ...entry }
                delete nextEntry[key]
                const next = { ...current }
                if (Object.keys(nextEntry).length) next[repoPath] = nextEntry
                else delete next[repoPath]
                sidebarSectionHeights.value = next
                return
            }
            if (!Number.isFinite(height)) return
            const value = Math.max(SIDEBAR_SECTION_MIN_HEIGHT, Math.round(height))
            sidebarSectionHeights.value = {
                ...current,
                [repoPath]: { ...current[repoPath], [key]: value },
            }
        }
        const commitColumns = ref<Record<CommitColumn, boolean>>({ ...COMMIT_COLUMN_DEFAULTS })
        watchEffect(() => {
            for (const stale of ['graph', 'message'] as const) delete (commitColumns.value as Record<string, boolean>)[stale]
        })
        const commitDateFormat = ref('dd/MM/yyyy HH:mm')
        /** Commit-graph lane colours (Commit history settings). Persisted; an unknown id falls back in `lanePaletteColors`. */
        const lanePalette = ref<LanePaletteId>(DEFAULT_LANE_PALETTE)

        /** Custom shortcuts (sync + app actions) per platform. Empty = use SHORTCUT_DEFAULTS. Persisted. */
        const shortcutOverrides = ref<ShortcutOverrideMap>({})
        watchEffect(() => {
            const raw = shortcutOverrides.value as unknown as Record<string, unknown>
            let dirty = false
            for (const [id, value] of Object.entries(raw)) {
                if (!(id in SHORTCUT_DEFAULTS)) {
                    delete raw[id]
                    dirty = true
                    continue
                }
                const def = SHORTCUT_DEFAULTS[id as CustomShortcutId]
                // Legacy shape (single string) → expand to both platforms.
                if (typeof value === 'string') {
                    if (!isValidSyncCombo(value) || value === def) {
                        delete raw[id]
                    } else {
                        raw[id] = { mac: value, win: value }
                    }
                    dirty = true
                    continue
                }
                if (!value || typeof value !== 'object') {
                    delete raw[id]
                    dirty = true
                    continue
                }
                const entry = value as Record<string, unknown>
                for (const platform of SHORTCUT_PLATFORMS) {
                    const combo = entry[platform]
                    if (combo === undefined || combo === null) {
                        if (combo === null) {
                            delete entry[platform]
                            dirty = true
                        }
                        continue
                    }
                    if (typeof combo !== 'string' || !isValidSyncCombo(combo) || combo === def) {
                        delete entry[platform]
                        dirty = true
                    }
                }
                for (const key of Object.keys(entry)) {
                    if (key !== 'mac' && key !== 'win') {
                        delete entry[key]
                        dirty = true
                    }
                }
                if (entry.mac === undefined && entry.win === undefined) {
                    delete raw[id]
                    dirty = true
                }
            }
            if (dirty) shortcutOverrides.value = { ...(raw as ShortcutOverrideMap) }
        })

        function getShortcut(id: CustomShortcutId, platform: ShortcutPlatform = currentPlatform()): string {
            return shortcutOverrides.value[id]?.[platform] ?? SHORTCUT_DEFAULTS[id]
        }

        function effectiveShortcuts(platform: ShortcutPlatform = currentPlatform()): Record<CustomShortcutId, string> {
            return {
                fetch: getShortcut('fetch', platform),
                pull: getShortcut('pull', platform),
                push: getShortcut('push', platform),
                openRepo: getShortcut('openRepo', platform),
                cloneRepo: getShortcut('cloneRepo', platform),
                searchCommits: getShortcut('searchCommits', platform),
                settings: getShortcut('settings', platform),
                commandPalette: getShortcut('commandPalette', platform),
                terminal: getShortcut('terminal', platform),
            }
        }

        function setShortcut(id: CustomShortcutId, combo: string, platform: ShortcutPlatform = currentPlatform()) {
            if (!isValidSyncCombo(combo)) return
            const next: ShortcutOverrideMap = { ...shortcutOverrides.value }
            if (combo === SHORTCUT_DEFAULTS[id]) {
                if (!next[id]) return
                const entry = { ...next[id] }
                delete entry[platform]
                if (entry.mac === undefined && entry.win === undefined) delete next[id]
                else next[id] = entry
            } else {
                next[id] = { ...next[id], [platform]: combo }
            }
            shortcutOverrides.value = next
        }

        function resetShortcuts() {
            shortcutOverrides.value = {}
        }

        function resetCommitColumns() {
            commitColumns.value = { ...COMMIT_COLUMN_DEFAULTS }
            commitDateFormat.value = 'dd/MM/yyyy HH:mm'
            lanePalette.value = DEFAULT_LANE_PALETTE
        }

        function setTheme(value: Theme) {
            theme.value = value
        }

        function setRepoTabColor(path: string, hex: string | null) {
            const next = { ...repoTabColors.value }
            if (hex) next[path] = hex
            else delete next[path]
            repoTabColors.value = next
        }

        function resetAppearance() {
            theme.value = DEFAULT_THEME
            fontSize.value = DEFAULT_FONT_SIZE
            zoom.value = DEFAULT_ZOOM
            uiFontFamily.value = ''
        }

        function resetGeneral() {
            refreshInterval.value = DEFAULT_REFRESH_INTERVAL
            updateCheckHours.value = DEFAULT_UPDATE_CHECK_HOURS
            toastDurationSec.value = DEFAULT_TOAST_DURATION_SEC
        }

        function resetTerminal() {
            terminalFontSize.value = DEFAULT_TERMINAL_FONT_SIZE
            terminalShell.value = 'pwsh'
            terminalFontFamily.value = DEFAULT_TERMINAL_FONT_FAMILY
            terminalMaxTabs.value = DEFAULT_TERMINAL_MAX_TABS
            terminalFullWidth.value = false
            terminalBackground.value = DEFAULT_TERMINAL_BACKGROUND
            terminalBackgroundColor.value = DEFAULT_TERMINAL_BACKGROUND_COLOR
        }

        watchEffect(() => {
            document.documentElement.dataset.theme = theme.value
        })
        // Page zoom, not CSS `zoom` on <html>: xterm mixes getBoundingClientRect coordinates with
        // unzoomed canvas cell metrics, so a CSS zoom makes every mouse selection drift by the factor.
        watchEffect(() => {
            window.api.setZoomFactor(zoomScale.value * fontScale.value)
        })

        return {
            theme,
            themeOptions,
            sidebarWidth,
            sidebarMini,
            rightPanelWidth,
            summaryHeight,
            ignoredHeight,
            conflictOutputHeight,
            fileViewMode,
            fileFilterMode,
            diffViewMode,
            showEntireFile,
            blameLens,
            diffShowHeaders,
            diffWrap,
            diffIgnoreWhitespace,
            aiCommitMode,
            aiRunRequest,
            tagPushToOrigin,
            localChangesMode,
            refreshInterval,
            updateCheckHours,
            lastSeenVersion,
            toastDurationSec,
            fontSize,
            zoom,
            fontScale,
            uiFontFamily,
            stepZoom,
            terminalFontSize,
            stepTerminalFontSize,
            terminalFontFamily,
            terminalShell,
            terminalMaxTabs,
            terminalFullWidth,
            terminalBackground,
            terminalBackgroundColor,
            codeFontSize,
            zoomCodeFontSize,
            repoTabColors,
            sidebarSections,
            sidebarSectionHeights,
            setSidebarSectionHeight,
            commitColumns,
            commitDateFormat,
            lanePalette,
            shortcutOverrides,
            getShortcut,
            effectiveShortcuts,
            setShortcut,
            resetShortcuts,
            resetCommitColumns,
            resetAppearance,
            resetGeneral,
            resetTerminal,
            setTheme,
            setRepoTabColor,
        }
    },
    {
        persist: {
            pick: [
                'theme',
                'sidebarWidth',
                'sidebarMini',
                'rightPanelWidth',
                'summaryHeight',
                'ignoredHeight',
                'conflictOutputHeight',
                'fileViewMode',
                'fileFilterMode',
                'diffViewMode',
                'showEntireFile',
                'blameLens',
                'diffShowHeaders',
                'diffWrap',
                'diffIgnoreWhitespace',
                'aiCommitMode',
                'tagPushToOrigin',
                'localChangesMode',
                'refreshInterval',
                'updateCheckHours',
                'lastSeenVersion',
                'toastDurationSec',
                'fontSize',
                'zoom',
                'uiFontFamily',
                'terminalFontSize',
                'terminalFontFamily',
                'terminalShell',
                'terminalMaxTabs',
                'terminalFullWidth',
                'terminalBackground',
                'terminalBackgroundColor',
                'codeFontSize',
                'repoTabColors',
                'sidebarSections',
                'sidebarSectionHeights',
                'commitColumns',
                'commitDateFormat',
                'lanePalette',
                'shortcutOverrides',
            ],
            afterHydrate: context => {
                // Persist hydration ($patch) lands after the setup body, so the legacy-size migration
                // cannot live next to the ref — the store would still hold defaults there.
                const store = context.store as unknown as {
                    $state: { terminalFontSize?: unknown; terminalFontFamily?: unknown }
                    $patch: (partial: { terminalFontSize?: number; terminalFontFamily?: string }) => void
                }
                if (store.$state.terminalFontSize === LEGACY_TERMINAL_FONT_SIZE) {
                    store.$patch({ terminalFontSize: DEFAULT_TERMINAL_FONT_SIZE })
                }
                // An untouched Windows default on macOS would fall straight through to bare `monospace`.
                const legacyFamily = store.$state.terminalFontFamily === LEGACY_TERMINAL_FONT_FAMILY
                if (legacyFamily && DEFAULT_TERMINAL_FONT_FAMILY !== LEGACY_TERMINAL_FONT_FAMILY) {
                    store.$patch({ terminalFontFamily: DEFAULT_TERMINAL_FONT_FAMILY })
                }
            },
        },
    }
)
