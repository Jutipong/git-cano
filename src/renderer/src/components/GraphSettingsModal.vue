<script setup lang="ts">
    import { computed, nextTick, ref, useTemplateRef } from 'vue'
    import ILucideCheck from '~icons/lucide/check'
    import ILucideHistory from '~icons/lucide/history'
    import ILucideLock from '~icons/lucide/lock'
    import ILucidePencil from '~icons/lucide/pencil'
    import ILucideRotateCcw from '~icons/lucide/rotate-ccw'

    import { useRepoStore } from '../stores/repo'
    import { useUiStore, type CommitColumn } from '../stores/ui'
    import { formatDatePattern } from '../utils/format'
    import { LANE_PALETTES, isLightTheme, lanePaletteColors, type LanePaletteId } from '../utils/lanePalettes'
    import { useModalA11y } from '../utils/modalA11y'
    import CloseXIcon from './CloseXIcon.vue'

    const emit = defineEmits<{ (e: 'close'): void }>()
    const dialog = useTemplateRef<HTMLElement>('dialog')
    const formatInput = useTemplateRef<HTMLInputElement>('formatInput')

    useModalA11y({
        active: () => true,
        container: dialog,
        onClose: () => emit('close'),
    })

    const ui = useUiStore()
    const repoStore = useRepoStore()

    const LOCKED_COLUMNS = ['Graph', 'Message']

    const COLUMNS: { key: CommitColumn; label: string }[] = [
        { key: 'author', label: 'Author' },
        { key: 'hash', label: 'Hash' },
        { key: 'date', label: 'Date' },
    ]

    const DEFAULT_DATE_FORMAT = 'dd/MM/yyyy HH:mm'

    const DATE_PRESETS = [
        { label: 'Default', pattern: 'dd/MM/yyyy HH:mm' },
        { label: 'ISO', pattern: 'yyyy-MM-dd HH:mm' },
        { label: 'US 12-hour', pattern: 'MM/dd/yy hh:mm a' },
        { label: 'Date only', pattern: 'dd/MM/yyyy' },
    ]

    const DATE_TOKENS = [
        { token: 'yyyy', hint: 'year' },
        { token: 'yy', hint: '2-digit' },
        { token: 'MM', hint: 'month' },
        { token: 'dd', hint: 'day' },
        { token: 'HH', hint: '0–23' },
        { token: 'hh', hint: '1–12' },
        { token: 'mm', hint: 'min' },
        { token: 'ss', hint: 'sec' },
        { token: 'a', hint: 'AM/PM' },
    ]
    const TOKEN_PATTERN = /yyyy|yy|MM|dd|HH|hh|mm|ss|a/

    const PREVIEW_ROWS = 6
    const previewCommits = computed(() => repoStore.commits.slice(0, PREVIEW_ROWS))
    const sampleDate = computed(() => previewCommits.value[0]?.date ?? new Date().toISOString())
    const effectivePattern = computed(() => ui.commitDateFormat.trim() || DEFAULT_DATE_FORMAT)

    /** Mirrors the history list: Graph + Message always, then the optional columns in their fixed order. */
    const previewGrid = computed(() => {
        const tracks = ['44px', 'minmax(0, 1fr)']
        if (ui.commitColumns.author) tracks.push('minmax(0, 96px)')
        if (ui.commitColumns.hash) tracks.push('60px')
        if (ui.commitColumns.date) tracks.push('auto')
        return tracks.join(' ')
    })

    const matchedPreset = computed(() => DATE_PRESETS.find(preset => preset.pattern === ui.commitDateFormat.trim()))
    // The custom field stays open once picked, even if the typed pattern happens to equal a preset.
    const customPicked = ref(!matchedPreset.value)
    const showCustom = computed(() => customPicked.value || !matchedPreset.value)
    const patternHasNoTokens = computed(() => {
        const pattern = ui.commitDateFormat.trim()
        return pattern !== '' && !TOKEN_PATTERN.test(pattern)
    })

    /** Swatches follow the open theme, so a light-theme user picks from the ink tones they will actually see. */
    const lightTheme = computed(() => isLightTheme(ui.theme))

    function paletteSwatches(id: LanePaletteId): readonly string[] {
        return lanePaletteColors(id, lightTheme.value)
    }

    const activePalette = computed(() => LANE_PALETTES.find(palette => palette.id === ui.lanePalette) ?? LANE_PALETTES[0])

    /* Tile thumbnail: ten short lane lines with a node each, like a slice of the real graph. */
    const LANE_STEP = 12
    const laneX = (index: number) => LANE_STEP / 2 + index * LANE_STEP
    const nodeY = (index: number) => (index % 2 ? 19 : 11)

    function previewNodeColor(lane: number): string {
        const colors = lanePaletteColors(ui.lanePalette, lightTheme.value)
        return colors[lane % colors.length]
    }

    function toggleColumn(key: CommitColumn) {
        ui.commitColumns[key] = !ui.commitColumns[key]
    }

    function pickPreset(pattern: string) {
        ui.commitDateFormat = pattern
        customPicked.value = false
    }

    async function pickCustom() {
        customPicked.value = true
        await nextTick()
        formatInput.value?.focus()
    }

    async function insertToken(token: string) {
        const input = formatInput.value
        const value = ui.commitDateFormat
        const start = input?.selectionStart ?? value.length
        const end = input?.selectionEnd ?? start
        ui.commitDateFormat = value.slice(0, start) + token + value.slice(end)
        await nextTick()
        const caret = start + token.length
        input?.focus()
        input?.setSelectionRange(caret, caret)
    }

    function resetToDefaults() {
        ui.resetCommitColumns()
        customPicked.value = false
    }
</script>

<template>
    <div class="modal-overlay">
        <div
            ref="dialog"
            class="graph-settings-modal"
            role="dialog"
            aria-modal="true"
            aria-labelledby="graph-settings-title"
            tabindex="-1">
            <div class="rebase-modal-header">
                <i-lucide-history
                    width="17"
                    height="17"
                    aria-hidden="true" />
                <span class="graph-settings-titles">
                    <strong id="graph-settings-title">Commit history</strong>
                    <small>Applies to every repository</small>
                </span>
                <span class="spacer" />
                <button
                    class="icon-btn danger commit-close-btn"
                    title="Close"
                    aria-label="Close"
                    @click="emit('close')">
                    <CloseXIcon />
                </button>
            </div>
            <div class="graph-settings-panes">
                <div class="graph-settings-controls">
                    <section>
                        <h3 class="graph-settings-section">Columns</h3>
                        <div
                            v-for="label in LOCKED_COLUMNS"
                            :key="label"
                            class="graph-settings-toggle locked"
                            title="Always shown">
                            <span>{{ label }}</span>
                            <i-lucide-lock
                                width="12"
                                height="12"
                                aria-label="Always shown" />
                        </div>
                        <button
                            v-for="column in COLUMNS"
                            :key="column.key"
                            class="graph-settings-toggle"
                            role="switch"
                            :aria-checked="ui.commitColumns[column.key]"
                            @click="toggleColumn(column.key)">
                            <span>{{ column.label }}</span>
                            <span
                                class="graph-settings-switch"
                                :class="{ on: ui.commitColumns[column.key] }"
                                aria-hidden="true" />
                        </button>
                    </section>
                    <section>
                        <h3 class="graph-settings-section">
                            Date format
                            <small v-if="!ui.commitColumns.date">Turn on Date to use</small>
                        </h3>
                        <fieldset
                            class="graph-settings-format"
                            :disabled="!ui.commitColumns.date">
                            <button
                                v-for="preset in DATE_PRESETS"
                                :key="preset.pattern"
                                class="graph-settings-preset"
                                :class="{ active: !showCustom && matchedPreset === preset }"
                                :aria-pressed="!showCustom && matchedPreset === preset"
                                @click="pickPreset(preset.pattern)">
                                <strong>{{ formatDatePattern(sampleDate, preset.pattern) }}</strong>
                                <small>{{ preset.label }} · {{ preset.pattern }}</small>
                            </button>
                            <button
                                class="graph-settings-preset custom"
                                :class="{ active: showCustom }"
                                :aria-pressed="showCustom"
                                @click="pickCustom">
                                <i-lucide-pencil
                                    width="12"
                                    height="12" />
                                <strong>Custom pattern…</strong>
                            </button>
                            <template v-if="showCustom">
                                <div
                                    class="graph-settings-custom"
                                    :class="{ invalid: patternHasNoTokens }">
                                    <input
                                        ref="formatInput"
                                        v-model="ui.commitDateFormat"
                                        aria-label="Custom date format"
                                        :placeholder="DEFAULT_DATE_FORMAT"
                                        spellcheck="false" />
                                </div>
                                <div class="graph-settings-tokens">
                                    <button
                                        v-for="item in DATE_TOKENS"
                                        :key="item.token"
                                        class="graph-settings-token"
                                        :title="`Insert ${item.token}`"
                                        @click="insertToken(item.token)">
                                        <code>{{ item.token }}</code>
                                        <span>{{ item.hint }}</span>
                                    </button>
                                </div>
                                <small
                                    v-if="patternHasNoTokens"
                                    class="graph-settings-format-note warn">
                                    No date tokens — every row would show this text as is.
                                </small>
                                <small
                                    v-else
                                    class="graph-settings-format-note">
                                    Click a token to insert it at the cursor.
                                </small>
                            </template>
                        </fieldset>
                    </section>
                </div>
                <div class="graph-settings-preview-pane">
                    <h3 class="graph-settings-section">Preview</h3>
                    <div
                        v-if="previewCommits.length"
                        class="graph-settings-preview">
                        <div
                            class="graph-settings-preview-row head"
                            :style="{ gridTemplateColumns: previewGrid }">
                            <span>Graph</span>
                            <span>Message</span>
                            <span v-if="ui.commitColumns.author">Author</span>
                            <span v-if="ui.commitColumns.hash">Hash</span>
                            <span
                                v-if="ui.commitColumns.date"
                                class="date">
                                Date
                            </span>
                        </div>
                        <div
                            v-for="commit in previewCommits"
                            :key="commit.hash"
                            class="graph-settings-preview-row"
                            :style="{ gridTemplateColumns: previewGrid }">
                            <span
                                class="graph-settings-preview-node"
                                :style="{ background: previewNodeColor(commit.lane) }"
                                aria-hidden="true" />
                            <span class="subject">{{ commit.subject }}</span>
                            <span
                                v-if="ui.commitColumns.author"
                                class="author">
                                {{ commit.author }}
                            </span>
                            <span
                                v-if="ui.commitColumns.hash"
                                class="hash">
                                {{ commit.shortHash }}
                            </span>
                            <span
                                v-if="ui.commitColumns.date"
                                class="date">
                                {{ formatDatePattern(commit.date, effectivePattern) }}
                            </span>
                        </div>
                    </div>
                    <p
                        v-else
                        class="graph-settings-preview-empty">
                        No commits to preview yet.
                    </p>
                    <section class="graph-settings-lanes">
                        <h3 class="graph-settings-section">
                            Lane colours
                            <small>{{ activePalette.description }}</small>
                        </h3>
                        <div class="graph-settings-palettes">
                            <button
                                v-for="palette in LANE_PALETTES"
                                :key="palette.id"
                                class="graph-settings-palette"
                                :class="{ active: ui.lanePalette === palette.id }"
                                :aria-pressed="ui.lanePalette === palette.id"
                                :title="palette.description"
                                @click="ui.lanePalette = palette.id">
                                <svg
                                    class="graph-settings-palette-lanes"
                                    viewBox="0 0 120 30"
                                    aria-hidden="true">
                                    <g
                                        v-for="(color, index) in paletteSwatches(palette.id)"
                                        :key="index">
                                        <line
                                            :x1="laneX(index)"
                                            :x2="laneX(index)"
                                            y1="3"
                                            y2="27"
                                            :stroke="color" />
                                        <circle
                                            :cx="laneX(index)"
                                            :cy="nodeY(index)"
                                            r="3.6"
                                            :fill="color" />
                                    </g>
                                </svg>
                                <span class="graph-settings-palette-name">{{ palette.label }}</span>
                                <span
                                    v-if="ui.lanePalette === palette.id"
                                    class="graph-settings-palette-check"
                                    aria-hidden="true">
                                    <i-lucide-check
                                        width="10"
                                        height="10" />
                                </span>
                            </button>
                        </div>
                    </section>
                </div>
            </div>
            <div class="graph-settings-actions">
                <button
                    class="btn"
                    title="Restore default columns, date format and lane colours"
                    @click="resetToDefaults">
                    <i-lucide-rotate-ccw
                        width="13"
                        height="13" />
                    Reset to defaults
                </button>
                <span class="spacer" />
                <button
                    class="btn primary"
                    @click="emit('close')">
                    Done
                </button>
            </div>
        </div>
    </div>
</template>
