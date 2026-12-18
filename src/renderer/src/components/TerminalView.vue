<script setup lang="ts">
    import { errorMessage } from '@shared/errors'
    import { nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
    import ILucideTriangleAlert from '~icons/lucide/triangle-alert'

    import { useUiStore, DEFAULT_TERMINAL_FONT_FAMILY } from '../stores/ui'
    import { isMac, isWindows } from '../utils/shortcuts'
    import { blockArtBackground, blockArtRects, fullBlockCells, verticalRuleRun } from '../utils/terminalBars'
    import { terminalCopyDecision } from '../utils/terminalCopy'
    import { primaryFontFamily, resolveTerminalFontFamily, terminalFontPx } from '../utils/terminalFont'
    import { resolveTerminalColors, type TerminalThemeTokens } from '../utils/terminalSchemes'
    import { shouldActivateTerminalLink } from '../utils/terminalLinks'
    import { subscribeTerminal } from '../utils/terminalStream'
    import { thaiClusterJoins } from '../utils/terminalThai'

    import type { IDisposable, Terminal } from '@xterm/xterm'

    import '@xterm/xterm/css/xterm.css'

    const props = defineProps<{
        /** Repo path whose shell this view shows — pinned so a mid-flight tab switch can't retarget it. */
        repoPath: string
        /** Identity of this shell (the pty key); the main process tags every chunk with it. */
        terminalId: string
        /** True while this terminal is the one the panel shows (siblings stay mounted but hidden). */
        visible: boolean
    }>()

    const emit = defineEmits<{ (e: 'exit'): void; (e: 'title', title: string): void }>()

    const ui = useUiStore()

    const host = ref<HTMLElement | null>(null)
    const failed = ref<string | null>(null)
    /** False until the shell produces its first chunk — drives the "Starting shell…" hint. */
    const started = ref(false)

    /**
     * A fresh pty emits escape sequences (window title, cursor/mode setup) within milliseconds, long before the shell has drawn anything —
     * the bundled conpty.dll can then hold the actual screen for seconds. Only real text counts as "the shell is up", or the hint would
     * blink away instantly.
     */
    function hasVisibleText(data: string): boolean {
        // Built from char codes so no control character ever appears in this source file.
        const esc = String.fromCharCode(27)
        const bel = String.fromCharCode(7)
        const osc = new RegExp(`${esc}\\][^${bel}]*${bel}`, 'g')
        const csi = new RegExp(`${esc}\\[[0-9;?]*[A-Za-z]`, 'g')
        return data.replace(osc, '').replace(csi, '').trim().length > 0
    }

    let term: Terminal | null = null
    let resizeObserver: ResizeObserver | null = null
    let screenObserver: ResizeObserver | null = null
    let settleTimer: ReturnType<typeof setInterval> | null = null
    /** Cell box (CSS px) from the last renderer-synced `.xterm-screen` — see `refreshCellSize`. */
    let cellSize: { width: number; height: number } | null = null
    let fontRefitSeq = 0
    let streamDisposer: (() => void) | null = null
    let renderDisposer: IDisposable | null = null
    let disposed = false

    /**
     * The primary family comes from Settings → Terminal (platform default: Consolas on Windows, SF Mono/Menlo on macOS); the stack always
     * keeps the Thai faces behind it — Thai has no monospace face on Windows, so the browser falls back per codepoint and lets GPOS stack
     * the vowels/tone marks. xterm's DOM renderer writes whole grapheme clusters into one <span>, which is what makes that shaping work —
     * the canvas renderer (removed in xterm 6) never shaped Thai at all. A pick whose font is not installed resolves back to the default.
     * SARA AM is the one Thai character that gets a cell of its own, so it needs the character joiner below (see `utils/terminalThai.ts`).
     */
    const family = resolveTerminalFontFamily(ui.terminalFontFamily, DEFAULT_TERMINAL_FONT_FAMILY)

    /**
     * The app's page zoom scales the whole renderer, while `terminalFontPx` divides out only the UI font scale so Settings → Terminal's
     * size stays absolute. Keeping the font in CSS px is what keeps xterm's cell metrics and its mouse coordinates
     * (`getBoundingClientRect`) in one space — never re-introduce a CSS `zoom` on `<html>`.
     */
    function fontSizePx(): number {
        return terminalFontPx(ui.terminalFontSize, ui.fontScale)
    }

    /**
     * Reads the app's live theme tokens and hands them to the picked Settings → Terminal → Background scheme, so xterm follows both the
     * theme and the body choice (`resolveTerminalColors` in `utils/terminalSchemes.ts`).
     */
    function themeColors() {
        const styles = getComputedStyle(document.documentElement)
        const read = (name: string, fallback: string) => styles.getPropertyValue(name).trim() || fallback
        const tokens: TerminalThemeTokens = {
            canvas: read('--canvas', '#101014'),
            surface1: read('--surface-1', '#16161d'),
            text: read('--text', '#e8e8f0'),
            green: read('--green', '#63d272'),
            surfaceHover: read('--surface-hover', '#2d2d40'),
        }
        return resolveTerminalColors(ui.terminalBackground, ui.terminalBackgroundColor, tokens)
    }

    /**
     * Ctrl/Cmd+click on a URL — plain text via the web-links addon, OSC 8 via `linkHandler`. The addon's default handler calls
     * `window.open`, which would create an Electron window instead of opening the user's browser; `app:openExternal` is the OS-browser
     * bridge.
     */
    function openLink(event: MouseEvent, uri: string) {
        if (!shouldActivateTerminalLink(event, uri)) return
        void window.api.openExternal(uri).catch(() => {})
    }

    /**
     * The cell box (CSS px) of the grid the renderer painted, measured from `.xterm-screen`. Only trustworthy while the
     * renderer's dimensions agree with `term.cols`/`term.rows`: a hidden view (`display: none` — a sibling tab/group pane is
     * showing, or the panel is toggled away) pauses the renderer on IntersectionObserver and defers its `handleResize` until
     * the view is shown again, while `term.cols` already holds the new width. Dividing that stale screen box by the new
     * `term.cols` makes the cell look many times too wide — a pane revealed at its new split size then got a bogus
     * single-digit grid whose `term.resize()` trimmed the prompt line (xterm skips reflowing the cursor line and the bundled
     * conpty.dll does not repaint on resize, so the cut stayed for good).
     */
    function screenCellSize(): { width: number; height: number } | null {
        if (!term || !term.cols || !term.rows) return null
        const screen = term.element?.querySelector<HTMLElement>('.xterm-screen')
        if (!screen || screen.offsetWidth === 0 || screen.offsetHeight === 0) return null
        const width = screen.offsetWidth / term.cols
        const height = screen.offsetHeight / term.rows
        return width > 0 && height > 0 ? { width, height } : null
    }

    /** Cache the cell size whenever the renderer itself resizes `.xterm-screen` — the one moment `cols`/`rows` and the DOM agree. */
    function refreshCellSize(): void {
        const measured = screenCellSize()
        if (measured) cellSize = measured
    }

    /**
     * Solve the grid from the box the terminal actually paints into, using the cached cell box (see `refreshCellSize`).
     * `cols` from the painted cell width rather than FitAddon because the addon keeps a scrollbar column set
     * (`DEFAULT_SCROLL_BAR_WIDTH`, 14px) out of the width it proposes even though `modern-ui.css` hides the viewport
     * scrollbar — the grid then stopped up to two columns short and left a dead band along its right edge (a TUI that paints
     * its own background, opencode's sidebar, shows that band as a differently-coloured strip). `rows` this way because the
     * addon reads the parent's computed height through `parseInt`, which yields `NaN` while the panel has no box yet (hidden,
     * or a reveal before the teleported layout settles) — the old fallback silently kept the previous `term.rows`, so a grid
     * solved too early stayed row-short until a font change forced another fit. The public `refresh` after a resize replaces
     * the full clear the addon used to force.
     */
    function fitGrid(): void {
        if (!term || !term.cols || !term.rows) return
        const hostEl = host.value
        const element = term.element
        if (!hostEl || !element) return
        if (hostEl.clientWidth === 0 || hostEl.clientHeight === 0) return
        // The first fit (inside `setup`, right after `term.open`) runs before the screen observer exists; its 80x24 box is in sync.
        const cell = cellSize ?? screenCellSize()
        if (!cell) return
        const style = getComputedStyle(element)
        const paddingX = (parseFloat(style.paddingLeft) || 0) + (parseFloat(style.paddingRight) || 0)
        const paddingY = (parseFloat(style.paddingTop) || 0) + (parseFloat(style.paddingBottom) || 0)
        const cols = Math.max(2, Math.floor((hostEl.clientWidth - paddingX) / cell.width))
        // `offsetHeight` is a whole-pixel rounding of the cell box, so dividing it out lands a hair off a clean row count. The
        // tolerance keeps a fit from flipping between n and n - 1 rows instead of settling (a fifth of a pixel at the default size).
        const rows = Math.max(1, Math.floor((hostEl.clientHeight - paddingY) / cell.height + 0.05))
        if (cols === term.cols && rows === term.rows) return
        term.resize(cols, rows)
        term.refresh(0, term.rows - 1)
    }

    function resizePty() {
        if (!term) return
        // A hidden view (a sibling tab is showing, or the whole panel is toggled away) has no box —
        // fitting it would report 0 cols/rows.
        if (!host.value || host.value.clientWidth === 0 || host.value.clientHeight === 0) return
        fitGrid()
        void window.api.terminalResize(props.terminalId, term.cols, term.rows).catch(() => {})
    }

    function stopSettle() {
        if (!settleTimer) return
        clearInterval(settleTimer)
        settleTimer = null
    }

    /** Re-fit briefly until the grid settles — covers fallback-font landings and debounced cell measure. */
    function startSettleRefits(durationMs: number) {
        stopSettle()
        const timer = setInterval(resizePty, 100)
        settleTimer = timer
        // Stop only this burst: a reveal or font change may have started its own `fitUntilStable` loop in the meantime.
        setTimeout(() => {
            if (settleTimer === timer) stopSettle()
        }, durationMs)
    }

    function nextFrame(): Promise<void> {
        return new Promise(resolve => requestAnimationFrame(() => resolve()))
    }

    /**
     * Fit until the grid stops moving. One fit is not enough in two places: a reveal measures the panel while the teleported
     * layout is still settling, and a font change measures xterm's cell box before its debounced `CharSizeService.measure` runs, so
     * both can land on a stale box and clip a row or column. The loop stops after two stable solves (or `maxAttempts`), so every
     * size in TERMINAL_FONT_SIZE_OPTIONS ends on a full grid. `stillCurrent` lets the font path drop its run when a newer pick lands.
     */
    function fitUntilStable(stillCurrent: () => boolean = () => true, maxAttempts = 10) {
        stopSettle()
        resizePty()
        if (!term) return
        let lastCols = term.cols
        let lastRows = term.rows
        let stable = 0
        let attempts = 0
        settleTimer = setInterval(() => {
            if (disposed || !term || !stillCurrent()) {
                stopSettle()
                return
            }
            resizePty()
            attempts += 1
            if (term.cols === lastCols && term.rows === lastRows) stable += 1
            else {
                stable = 0
                lastCols = term.cols
                lastRows = term.rows
            }
            if (stable >= 2 || attempts >= maxAttempts) stopSettle()
        }, 100)
    }

    /**
     * Re-solve the grid after a font change. xterm re-measures the cell box on a later task (debounced CharSizeService.measure), so
     * fitting immediately reuses the stale cell size and the last row/column clips for some sizes. Wait for the new face, let two
     * frames pass for the re-measure, fit, then burst refits until fallback fonts settle.
     */
    async function refitAfterFontChange(seq: number, familyStack: string, size: number) {
        try {
            await document.fonts.load(`${size}px "${primaryFontFamily(familyStack)}"`)
            await document.fonts.ready
        } catch {
            // A load failure just means xterm measures a fallback — still refit below.
        }
        if (disposed || seq !== fontRefitSeq) return
        await nextFrame()
        if (disposed || seq !== fontRefitSeq) return
        await nextFrame()
        if (disposed || seq !== fontRefitSeq || !term) return
        // Measure the rule stripes from the loaded face — a probe before `document.fonts.load`
        // resolves would read the fallback's stroke widths.
        measureRuleWidths(familyStack, size)
        fitUntilStable(() => seq === fontRefitSeq && !disposed)
    }

    /**
     * TUIs paint bars and rules with half/full block glyphs — opencode's input-box footer uses `▀`, the sys-status sidebar meters use `█` +
     * `░`. At fractional display scales each glyph's antialiased edge falls a hair short of the cell, so a run shows a faint vertical seam
     * at every boundary. Tag those spans so a solid background in the glyph's own colour can sit behind them (`.terminal-bar` /
     * `.terminal-block` in modern-ui.css) — the antialiasing then blends into the identical colour.
     *
     * Vertical rules (`│` / `┃`) get the same treatment for a different reason: a rail is one glyph per row, and a font whose box-drawing
     * ink stops at ascent..descent (Consolas) leaves a 1px background gap at every row boundary because xterm's cell is as tall as the
     * font's line box, typographic line gap included — the rail then reads as a dashed line. JetBrains Mono, its NFM cut and Cascadia Mono
     * never show it: their box glyphs overshoot the line box. `.terminal-rule-light` / `.terminal-rule-heavy` paint a stripe across the
     * cell so consecutive rows overlap in any font (half-cell caps included).
     *
     * Must run in the same frame as the row rewrite (`term.onRender`, synchronously): deferring it to a later `requestAnimationFrame`
     * leaves one painted frame of raw glyphs. TUIs that repaint the bar every frame (opencode while streaming) then show it as a dashed
     * line for as long as they run.
     */
    const BAR_RUN = /^\u2580+$/
    /** A single `█` is a scrollbar cell or block-art dot, not a meter — only paint runs. */
    const MIN_BLOCK_CELLS = 2
    const RULE_PROPS = ['--rule-cells', '--rule-fill', '--rule-anchor'] as const

    /**
     * Hand the stripe's box to the CSS: how many leading cells the rule covers (a gutter padded with same-colour blanks must not be
     * striped), and — for the half-cell caps a rail ends on — which half of the cell it fills, so a `╹` does not grow a tail the TUI never
     * drew. Runs on every row of every render, so a span that is not (and was not) a rule leaves without touching its style.
     */
    function applyRuleBox(span: HTMLElement, rule: ReturnType<typeof verticalRuleRun>) {
        if (!rule) {
            if (!span.style.getPropertyValue('--rule-cells')) return
            for (const prop of RULE_PROPS) span.style.removeProperty(prop)
            return
        }
        span.style.setProperty('--rule-cells', String(rule.cells))
        span.style.setProperty('--rule-fill', rule.part === 'full' ? '100%' : '50%')
        // A percentage background position anchors the stripe's bottom to the cell's (100% = bottom).
        span.style.setProperty('--rule-anchor', rule.part === 'bottom' ? '100%' : '0')
    }

    /**
     * Only the rows xterm just rebuilt (`start..end`): it replaces a rewritten row's spans with fresh ones, so untouched rows keep their
     * tags. Scanning every span of the screen on each render was the terminal's biggest CPU cost under heavy output.
     */
    function markBars({ start, end }: { start: number; end: number }) {
        const rows = host.value?.querySelector('.xterm-rows')?.children
        if (!rows) return
        for (let row = start; row <= end && row < rows.length; row++) {
            for (const span of rows[row].querySelectorAll<HTMLElement>('span')) markSpan(span)
        }
    }

    /** Every glyph the passes below look for (`│ ┃`, the rail caps, `▀ █ ░`, the quarter blocks) sits in U+2500–U+259F. */
    const BOX_OR_BLOCK_GLYPH = /[─-▟]/

    function markSpan(span: HTMLElement) {
        const text = span.textContent ?? ''
        // A fresh span carries no tags yet, so plain text (nearly every span) has nothing to set or clear.
        if (!BOX_OR_BLOCK_GLYPH.test(text)) return
        // A cursor span paints its own block — leave it alone so the cursor stays visible.
        const cursor = span.classList.contains('xterm-cursor')
        span.classList.toggle('terminal-bar', !cursor && BAR_RUN.test(text))
        const cells = cursor ? 0 : fullBlockCells(text)
        const block = cells >= MIN_BLOCK_CELLS
        span.classList.toggle('terminal-block', block)
        if (block) span.style.setProperty('--block-count', String(cells))
        else if (span.style.getPropertyValue('--block-count')) span.style.removeProperty('--block-count')
        const rule = cursor ? null : verticalRuleRun(text)
        span.classList.toggle('terminal-rule-light', rule?.kind === 'light')
        span.classList.toggle('terminal-rule-heavy', rule?.kind === 'heavy')
        applyRuleBox(span, rule)
        applyBlockArt(span, cursor ? null : blockArtRects(text))
    }

    /**
     * Block art (Claude Code's `▐▛███▜▌` logo) mixes quarter glyphs, so neither the `▀` bar nor the meter pass claims it, and drawn as
     * glyphs every cell boundary shows the same antialiased seam. `.terminal-art` hides the glyphs and paints the filled quarters as solid
     * backgrounds instead — the way Windows Terminal's builtin glyphs draw them — so the shape is seamless in any font, even one that lacks
     * the quarter glyphs (Consolas). A span that stops being art drops the properties again.
     */
    const ART_PROPS = ['--art-image', '--art-size', '--art-position'] as const
    function applyBlockArt(span: HTMLElement, rects: ReturnType<typeof blockArtRects>) {
        span.classList.toggle('terminal-art', rects !== null)
        if (!rects) {
            if (!span.style.getPropertyValue('--art-image')) return
            for (const prop of ART_PROPS) span.style.removeProperty(prop)
            return
        }
        // Block elements are single BMP code units, so the span's length is its cell count.
        const background = blockArtBackground(rects, (span.textContent ?? '').length)
        span.style.setProperty('--art-image', background.image)
        span.style.setProperty('--art-size', background.size)
        span.style.setProperty('--art-position', background.position)
    }

    /**
     * `markBars()` paints a stripe behind solid vertical rules, and that stripe has to be exactly as wide as the glyph's stroke: a run's
     * end cap or a cursor cell carries no stripe, so a guess that is too wide leaves a visible step in the rail. Every family draws `│`/`┃`
     * at its own width (Consolas 0.073/0.147 em, JetBrains Mono 0.1/0.2 em), so read the ink width from the font itself. Probe at a large
     * em and divide — Chromium snaps `actualBoundingBox*` to whole pixels, which at 14px would be a ±1px error. Fail-open: the CSS keeps an
     * `em` fallback when this cannot measure.
     */
    const RULE_PROBE_EM = 100
    function measureRuleWidths(family: string, size: number) {
        const el = host.value
        const ctx = document.createElement('canvas').getContext('2d')
        if (!el || !ctx) return
        ctx.font = `${RULE_PROBE_EM}px ${family}`
        const inkWidth = (char: string) => {
            const metrics = ctx.measureText(char)
            // `actualBoundingBoxLeft` grows leftwards, so the edges are the sum, not the difference.
            const width = Math.max(0, metrics.actualBoundingBoxLeft + metrics.actualBoundingBoxRight)
            return (width / RULE_PROBE_EM) * size
        }
        // A face that lacks the glyph measures 0 — keep the CSS `em` fallback rather than a 0px stripe.
        const light = inkWidth('\u2502')
        const heavy = inkWidth('\u2503')
        if (light > 0) el.style.setProperty('--rule-light-width', `${light.toFixed(2)}px`)
        if (heavy > 0) el.style.setProperty('--rule-heavy-width', `${heavy.toFixed(2)}px`)
    }

    /**
     * Xterm measures the character cell once at construction and caches it. Creating the Terminal before the stylesheets and fallback fonts
     * are ready yields a wrong cell size, and every Thai combining mark then lands off its column.
     */
    async function waitForFonts(family: string, size: number) {
        const sheets = Array.from(document.querySelectorAll<HTMLLinkElement>('link[rel="stylesheet"]'))
        await Promise.all(
            sheets.map(
                link =>
                    new Promise<void>(resolve => {
                        if (link.sheet) {
                            resolve()
                            return
                        }
                        link.addEventListener('load', () => resolve(), { once: true })
                        link.addEventListener('error', () => resolve(), { once: true })
                    })
            )
        )
        await document.fonts.ready
        // Preload the picked face before xterm measures its cell — otherwise the first measure
        // uses a fallback metric and Thai marks drift off their column until the fonts settle.
        try {
            await document.fonts.load(`${size}px "${family}"`)
        } catch {
            // Uninstalled faces resolve to the default stack before this point; a load failure
            // here just means xterm measures a fallback — never fatal.
        }
    }

    async function setup() {
        if (!host.value || term) return

        // The shell is spawned BEFORE xterm is built. Waiting for the xterm chunk and the fallback
        // fonts first kept a fresh terminal blank for over a second (and the bundled ConPTY made it
        // worse), so the shell starts immediately and its first screen is buffered here until xterm
        // can paint it.
        const pending: string[] = []
        // Stream output only for this shell — the main process tags every chunk with its id and
        // `subscribeTerminal` routes it here, so other shells' traffic never reaches this view.
        streamDisposer = subscribeTerminal(props.terminalId, {
            data: data => {
                // Only until the shell is up — the check builds two regexes per chunk, and every chunk after that would pay for nothing.
                if (!started.value && hasVisibleText(data)) started.value = true
                if (term) term.write(data)
                else pending.push(data)
            },
            exit: () => {
                started.value = true
                // The shell ended on its own (exit / Ctrl+D / crash) — the panel drops just this tab
                // exactly like a manual close, so it simply disappears. No confirm and no toast: there is
                // nothing left to end. The view repaints from `pending` either way.
                emit('exit')
            },
        })
        // 80x24 is only the opening size — the real one arrives with the first fit once xterm exists.
        const spawn = window.api.terminalCreate(props.terminalId, props.repoPath, 80, 24, ui.terminalShell).catch(error => {
            failed.value = errorMessage(error)
        })

        await waitForFonts(primaryFontFamily(family), fontSizePx())
        if (disposed || !host.value) return
        measureRuleWidths(family, fontSizePx())
        // Loaded lazily so the terminal chunk (xterm) only ships when a panel actually opens.
        const [{ Terminal }, { Unicode11Addon }, { WebLinksAddon }, { ImageAddon }] = await Promise.all([
            import('@xterm/xterm'),
            import('@xterm/addon-unicode11'),
            import('@xterm/addon-web-links'),
            import('@xterm/addon-image'),
        ])
        if (disposed) return

        const colors = themeColors()
        term = new Terminal({
            // A steady caret: xterm blinks with an infinite CSS animation, which kept a focused idle terminal at ~6% CPU.
            cursorBlink: false,
            cursorStyle: 'bar',
            cursorWidth: 2,
            cursorInactiveStyle: 'bar',
            fontFamily: family,
            fontSize: fontSizePx(),
            // Must be exactly 1.0: block-element ASCII art (opencode's logo) fills the em box, and a
            // taller cell leaves a visible gap in the art.
            lineHeight: 1.0,
            // The bundled conpty.dll (~1.22+) leaves the cursor line to the terminal on resize (it sends no repaint),
            // while xterm skips reflowing that line by default — a pane narrower than its prompt cut the prompt off for
            // good. VS Code enables this for the same ConPTY dll; elsewhere bash/zsh reflow their own prompt line.
            reflowCursorLine: isWindows,
            // ~12 bytes per cell: 2000 rows at 120 columns is ~3 MB per tab (5000 was ~7 MB).
            scrollback: 2000,
            // The theme only hands xterm bg/fg/cursor/selection, so the 16 ANSI colours stay xterm's dark-background defaults —
            // yellow/white/cyan output is unreadable on the light themes and on a light body picked in Settings → Terminal →
            // Background. Lift only the cells that fall below WCAG AA (this covers the default foreground too).
            minimumContrastRatio: 4.5,
            // xterm 6 moved Unicode11Addon behind the proposed API.
            allowProposedApi: true,
            // Answer XTWINOPS size queries (CSI 14t/16t/18t). xterm swallows 14t/16t without these
            // flags, so a TUI that asks for the terminal/cell pixel box (opencode/OpenTUI does)
            // would get no reply at all.
            windowOptions: { getWinSizePixels: true, getCellSizePixels: true, getWinSizeChars: true },
            // OSC 8 hyperlinks (xterm's built-in provider) would otherwise `confirm()` and then
            // `window.open`; route them through the same OS-browser handler as plain-text URLs.
            linkHandler: { activate: openLink },
            theme: {
                background: colors.background,
                foreground: colors.foreground,
                cursor: colors.cursor,
                selectionBackground: colors.selectionBackground,
            },
        })
        // Unicode 11 widths match what the pi TUI assumes; xterm 6's DOM renderer does the shaping.
        const unicode11 = new Unicode11Addon()
        term.loadAddon(unicode11)
        term.unicode.activeVersion = '11'
        // Plain-text URLs become links; `openLink` replaces the addon's `window.open` default.
        term.loadAddon(new WebLinksAddon(openLink))
        // Inline images (Sixel / iTerm IIP): modern-ui.css stacks the addon's canvas BELOW the DOM
        // rows, so text stays readable over an image. A decoder failure (CSP/WASM) must never take
        // the shell down with it.
        try {
            term.loadAddon(
                new ImageAddon({
                    sixelSupport: true,
                    iipSupport: true,
                    enableSizeReports: false,
                    // MB of decoded image pixels kept per tab (the addon default is 128).
                    storageLimit: 16,
                })
            )
        } catch {
            // The shell stays usable without image support.
        }
        term.open(host.value)
        // SARA AM gets a cell of its own, so a solo `ำ` is shaped alone and the macOS Thai faces draw it on a dotted circle one
        // column off its consonant. Join the cluster's cells so the browser shapes `จำ` as one run (see `utils/terminalThai.ts`);
        // must come after `open()` — xterm throws "Terminal must be opened first" otherwise.
        term.registerCharacterJoiner(thaiClusterJoins)
        // xterm rewrites row spans on every screen refresh, so re-tag the `▀` runs in the same
        // frame — deferring it to rAF paints one frame of seamed glyphs on every TUI repaint.
        renderDisposer = term.onRender(markBars)
        // The window title a program sets (OSC 0/2) names the tab, like Windows Terminal does; the store cleans and dedupes it.
        term.onTitleChange(title => emit('title', title))
        term.onData(data => void window.api.terminalWrite(props.terminalId, data).catch(() => {}))
        // Ctrl+C is the shell's interrupt (xterm writes ETX for it) — copy piggybacks Windows-Terminal
        // style: Ctrl+Shift+C always copies, a plain Ctrl+C copies only while text is selected, and
        // macOS keeps Cmd+C. Returning false stops xterm from also sending 0x03 on a copy press.
        // Ctrl+V / Ctrl+Shift+V paste the same way (xterm would send a literal ^V); `term.paste()` keeps bracketed paste.
        // An image-only clipboard (a screenshot) has no text to paste: TUIs such as opencode and Claude Code read the
        // image from the OS clipboard themselves when they receive Ctrl+V, so forward the key instead of swallowing it.
        async function pasteClipboard(): Promise<void> {
            const text = await navigator.clipboard.readText().catch(() => '')
            if (text) {
                term?.paste(text)
                return
            }
            const hasImage = await window.api.clipboardHasImage().catch(() => false)
            if (hasImage && !disposed) void window.api.terminalWrite(props.terminalId, '\x16').catch(() => {})
        }
        term.attachCustomKeyEventHandler(event => {
            if (!term) return true
            const action = terminalCopyDecision(event, term.hasSelection(), isMac)
            if (action === 'pass') return true
            event.preventDefault()
            if (action === 'paste') {
                void pasteClipboard()
            } else if (action === 'copy') {
                void navigator.clipboard.writeText(term.getSelection()).catch(() => {})
                // Clear after copying so the next Ctrl+C goes back to interrupting a running command.
                term.clearSelection()
            }
            return false
        })
        // Paint whatever the shell already produced while xterm was being built.
        for (const chunk of pending) if (term) term.write(chunk)
        pending.length = 0
        resizePty()

        await spawn
        // The view can unmount while the create call is in flight (tab closed quickly) —
        // touching the disposed terminal after the await would throw.
        if (disposed || !term) return
        if (failed.value) return
        term.focus()
        // Chromium re-measures the cell height when a fallback font lands (~0.7s in), so the first
        // fit can be one row too tall and the last row clipped — re-fit briefly until it settles.
        startSettleRefits(2000)
    }

    // Registered synchronously in setup, not inside onMounted after its awaits: a watcher created after an `await` has no active
    // component scope, so Vue never stops it on unmount and every closed terminal would leak its closure. All callbacks no-op until
    // `term` exists.

    // A hidden view reports no box, so re-solve the grid when it becomes the showing tab again. The reveal also repaints: the
    // panel comes back at whatever size the docked/expanded layout gives it now, and a grid solved from the box it had before
    // being hidden (repo switch, workspace switch, the panel toggle) would leave it short of the panel until something else forced
    // a resize — which is why nudging the font size used to "fix" it. Fitting until the grid stops covers the frame where the
    // teleported layout has not settled yet.
    watch(
        () => props.visible,
        shown => {
            if (!shown) {
                stopSettle()
                return
            }
            void nextTick(() => {
                fitUntilStable()
                if (term) term.refresh(0, term.rows - 1)
            })
        }
    )
    // Re-tint when the theme or the Background scheme changes while the panel is open. `flush: 'post'` because the store writes
    // `data-theme` from a component-less `watchEffect`, which Vue queues after this component's pre-flush watchers — reading the tokens
    // earlier returns the previous theme's colours and the terminal stays on the old background.
    watch(
        () => [ui.theme, ui.terminalBackground, ui.terminalBackgroundColor] as const,
        () => {
            if (!term) return
            // Replace the whole theme: a scheme switch can change every colour, and xterm merges the object over its own defaults.
            term.options.theme = themeColors()
            resizePty()
        },
        { flush: 'post' }
    )
    // Page zoom changes the terminal's CSS-pixel box (the ResizeObserver usually catches it, but a
    // same-size box can slip through), so re-solve the grid on the next layout frame.
    watch(
        () => ui.zoom,
        () => nextTick(() => resizePty())
    )
    // The terminal's font is its own setting, decoupled from the UI font size — apply it live to
    // every open view and re-solve the grid. xterm re-measures the cell box on a later task,
    // so refitting immediately would compute cols/rows from the stale cell size and clip x/y
    // for some sizes — refitAfterFontChange waits for the face + stable grid instead.
    watch(
        () => [ui.terminalFontSize, ui.terminalFontFamily, ui.fontScale] as const,
        () => {
            if (!term) return
            const familyStack = resolveTerminalFontFamily(ui.terminalFontFamily, DEFAULT_TERMINAL_FONT_FAMILY)
            term.options.fontSize = fontSizePx()
            term.options.fontFamily = familyStack
            fontRefitSeq += 1
            void refitAfterFontChange(fontRefitSeq, familyStack, fontSizePx())
        }
    )

    onMounted(async () => {
        await nextTick()
        await setup()
        if (host.value) {
            resizeObserver = new ResizeObserver(() => resizePty())
            resizeObserver.observe(host.value)
            const screen = term?.element?.querySelector<HTMLElement>('.xterm-screen')
            if (screen) {
                refreshCellSize()
                screenObserver = new ResizeObserver(() => refreshCellSize())
                screenObserver.observe(screen)
            }
        }
    })

    onBeforeUnmount(() => {
        disposed = true
        stopSettle()
        resizeObserver?.disconnect()
        resizeObserver = null
        screenObserver?.disconnect()
        screenObserver = null
        streamDisposer?.()
        renderDisposer?.dispose()
        streamDisposer = null
        renderDisposer = null
        // The pty is NOT killed here: it is owned by the store's close actions (panel ✕, repo tab
        // close, kill all) and by the app-quit cleanup — a panel unmounting means "hidden", not "dead".
        term?.dispose()
        term = null
    })

    /** Called by the panel when its tab is clicked — a shell you can't type into is useless. */
    function focus() {
        term?.focus()
    }

    defineExpose({ focus })
</script>

<template>
    <div class="terminal-view">
        <div
            ref="host"
            class="terminal-host" />
        <!--
            The bundled conpty.dll withholds a new shell's first screen for ~3 s. Without a hint the
            panel just looks broken (an empty box) until the prompt lands, so say what is happening.
        -->
        <p
            v-if="!started && !failed"
            class="terminal-starting">
            Starting shell…
        </p>
        <p
            v-if="failed"
            class="terminal-error">
            <i-lucide-triangle-alert
                width="13"
                height="13" />
            {{ failed }}
        </p>
    </div>
</template>
