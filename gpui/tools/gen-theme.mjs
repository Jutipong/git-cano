// Generates crates/cano-app/src/theme/tokens.rs from the design tokens in src/renderer/src/styles.css
// (plan §5.5: never hand-type colour values). Run: node gpui/tools/gen-theme.mjs [--check]
//
// Decision (13/12/2026, docs/gpui-progress.md): the GPUI app ships the `dark` theme only — the other five
// Electron themes are not ported. Source of truth is therefore the single `dark`/`:root` block (base `.tok-*`
// colours included). `color-mix()`/multi-token values (focus-ring) are not pure colours and are composed in
// theme.rs from `--teal` instead.

import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const cssPath = join(root, 'src/renderer/src/styles.css');
const outPath = join(root, 'gpui/crates/cano-app/src/theme/tokens.rs');
const THEMES = ['dark'];

const css = readFileSync(cssPath, 'utf8').replace(/\/\*[\s\S]*?\*\//g, ' ');

/** Selector-group → declaration block pairs. */
function blocks(text) {
    const out = [];
    const re = /([^{}]+)\{([^{}]*)\}/g;
    let m;
    while ((m = re.exec(text))) out.push({ selector: m[1].trim(), body: m[2] });
    return out;
}

function declarations(body) {
    const map = new Map();
    for (const decl of body.split(';')) {
        const m = decl.match(/^\s*(--[a-z0-9-]+)\s*:\s*(.+?)\s*$/);
        if (m) map.set(m[1], m[2]);
    }
    return map;
}

const themeBlocks = new Map();
let shared = new Map();
for (const { selector, body } of blocks(css)) {
    const theme = selector.match(/\[data-theme='([a-z-]+)'\]/);
    if (theme && THEMES.includes(theme[1])) {
        themeBlocks.set(theme[1], declarations(body));
    } else if (selector === ':root') {
        shared = declarations(body);
    }
}
const base = themeBlocks.get('dark');
if (!base || shared.size === 0) throw new Error('theme blocks not found in styles.css');

/** Effective token map per theme (dark base overridden by the theme block). */
const effective = new Map();
for (const name of THEMES) {
    const merged = new Map(base);
    for (const [k, v] of themeBlocks.get(name) ?? []) merged.set(k, v);
    effective.set(name, merged);
}

/** Parses a pure CSS colour to 0xRRGGBBAA, or null. A trailing colour in a multi-token value (hard shadow) also counts. */
function parseColor(value) {
    const v = value.trim();
    let m = v.match(/^#([0-9a-f]{3})$/i);
    if (m) {
        const [r, g, b] = [...m[1]].map(c => parseInt(c + c, 16));
        return pack(r, g, b, 255);
    }
    m = v.match(/^#([0-9a-f]{6})$/i);
    if (m) return pack(parseInt(m[1].slice(0, 2), 16), parseInt(m[1].slice(2, 4), 16), parseInt(m[1].slice(4, 6), 16), 255) ;
    m = v.match(/^rgba?\(\s*(\d+)[ ,]+(\d+)[ ,]+(\d+)(?:\s*[,/]\s*([\d.]+)(%?))?\s*\)$/i);
    if (m) {
        let a = 255;
        if (m[4] !== undefined) a = Math.round((m[5] ? parseFloat(m[4]) / 100 : parseFloat(m[4])) * 255);
        return pack(+m[1], +m[2], +m[3], a);
    }
    const tail = v.match(/(#[0-9a-f]{3,6}|rgba?\([^)]*\))\s*$/i);
    if (tail && tail[1] !== v) return parseColor(tail[1]);
    return null;
}
function pack(r, g, b, a) {
    return (r << 24) | (g << 16) | (b << 8) | a;
}
const hex = n => '0x' + (n >>> 0).toString(16).padStart(8, '0');
const field = cssVar => cssVar.replace(/^--/, '').replace(/-/g, '_');
const constName = cssVar => cssVar.replace(/^--/, '').replace(/-/g, '_').toUpperCase();

// Colour fields: union over themes of vars whose effective value parses as a colour, in first-appearance order.
const colorFields = [];
{
    const seen = new Set();
    for (const name of THEMES) {
        for (const [k, v] of effective.get(name)) {
            if (!seen.has(k) && parseColor(v) !== null) {
                seen.add(k);
                colorFields.push(k);
            }
        }
    }
    // CSS fallbacks used by consumers: var(--diff-add, var(--green)) / var(--diff-del, var(--red)).
    for (const [k, fallback] of [['--diff-add', '--green'], ['--diff-del', '--red']]) {
        if (!seen.has(k)) {
            seen.add(k);
            colorFields.push(k);
        }
    }
}

// Syntax-token colours (.tok-*): base rules in styles.css, per-theme overrides in modern-ui.css (loaded after).
const TOK_NAMES = ['comment', 'string', 'number', 'keyword', 'function', 'param', 'type', 'support'];
const tokBase = new Map();
const tokOverride = new Map(THEMES.map(t => [t, new Map()]));
function tokColorsFrom(file, scoped) {
    const text = readFileSync(file, 'utf8').replace(/\/\*[\s\S]*?\*\//g, ' ');
    for (const { selector, body } of blocks(text)) {
        const one = selector.split(',').map(s => s.trim());
        for (const sel of one) {
            const scopedMatch = sel.match(/^\[data-theme='([a-z-]+)'\] \.tok-([a-z]+)$/) ?? sel.match(/^:root\[data-theme='([a-z-]+)'\] \.tok-([a-z]+)$/);
            const plainMatch = sel.match(/^\.tok-([a-z]+)$/);
            const colorDecl = body.match(/(?:^|;)\s*color\s*:\s*([^;]+)/);
            if (!colorDecl) continue;
            const color = parseColor(colorDecl[1].trim());
            if (color === null) continue;
            if (scoped && scopedMatch && tokOverride.has(scopedMatch[1]) && TOK_NAMES.includes(scopedMatch[2])) {
                tokOverride.get(scopedMatch[1]).set(scopedMatch[2], color);
            } else if (!scoped && plainMatch && TOK_NAMES.includes(plainMatch[1])) {
                tokBase.set(plainMatch[1], color);
            }
        }
    }
}
tokColorsFrom(cssPath, false);
tokColorsFrom(join(root, 'src/renderer/src/modern-ui.css'), true);
function tokColorOf(theme, tokName) {
    return tokOverride.get(theme).get(tokName) ?? tokBase.get(tokName) ?? null;
}
for (const n of TOK_NAMES) if (!tokBase.has(n)) throw new Error(`missing base .tok-${n} colour`);

function colorOf(theme, cssVar) {
    const map = effective.get(theme);
    if (map.has(cssVar)) return parseColor(map.get(cssVar));
    if (cssVar === '--diff-add') return parseColor(map.get('--green'));
    if (cssVar === '--diff-del') return parseColor(map.get('--red'));
    return null;
}

const fmtNum = n => (Number.isInteger(n) ? n.toFixed(1) : String(Math.round(n * 10000) / 10000));

function numOf(theme, cssVar, sharedVal) {
    const raw = effective.get(theme).get(cssVar) ?? shared.get(cssVar) ?? sharedVal;
    const m = String(raw).match(/^(-?[\d.]+)(px|%)?$/);
    if (!m) throw new Error(`not numeric: ${cssVar} = ${raw}`);
    const n = parseFloat(m[1]);
    return m[2] === '%' ? n / 100 : n;
}

function fontStack(theme, cssVar) {
    const raw = effective.get(theme).get(cssVar);
    return raw.split(',').map(s => s.trim().replace(/^['"]|['"]$/g, '')).filter(Boolean);
}

// Rust string literals (font names may contain spaces but no quotes).
const rustList = list => '&[' + list.map(s => JSON.stringify(s)).join(', ') + ']';

function generate() {
    const lines = [];
    lines.push('// @generated by gpui/tools/gen-theme.mjs from src/renderer/src/styles.css - do not edit.');
    lines.push('// Colour values are packed 0xRRGGBBAA. Field names mirror the CSS custom properties');
    lines.push('// (`--surface-0` -> `surface_0`). Regenerate after changing tokens in styles.css.');
    lines.push('');
    lines.push('pub struct ThemeColors {');
    for (const f of colorFields) lines.push(`    pub ${field(f)}: u32,`);
    for (const n of TOK_NAMES) lines.push(`    pub tok_${n}: u32,`);
    lines.push('}');
    lines.push('');
    for (const name of THEMES) {
        lines.push(`pub const ${constName('--' + name)}: ThemeColors = ThemeColors {`);
        for (const f of colorFields) {
            const v = colorOf(name, f);
            if (v === null) throw new Error(`no colour for ${name} ${f}`);
            lines.push(`    ${field(f)}: ${hex(v)},`);
        }
        for (const n of TOK_NAMES) lines.push(`    tok_${n}: ${hex(tokColorOf(name, n))},`);
        lines.push('};');
        lines.push('');
    }
    lines.push('pub struct ThemeMetrics {');
    lines.push('    pub radius_card: f32,');
    lines.push('    pub radius_pill: f32,');
    lines.push('    pub diff_row_tint: f32,');
    lines.push('    pub diff_mark_strength: f32,');
    lines.push('    pub focus_offset: f32,');
    lines.push('    pub font_ui: &\'static [&\'static str],');
    lines.push('    pub font_mono: &\'static [&\'static str],');
    lines.push('}');
    lines.push('');
    for (const name of THEMES) {
        lines.push(`pub const ${constName('--' + name)}_METRICS: ThemeMetrics = ThemeMetrics {`);
        lines.push(`    radius_card: ${fmtNum(numOf(name, '--radius-card', '12px'))},`);
        lines.push(`    radius_pill: ${fmtNum(numOf(name, '--radius-pill', '999px'))},`);
        lines.push(`    diff_row_tint: ${fmtNum(numOf(name, '--diff-row-tint', '0%'))},`);
        lines.push(`    diff_mark_strength: ${fmtNum(numOf(name, '--diff-mark-strength', '0%'))},`);
        lines.push(`    focus_offset: ${fmtNum(numOf(name, '--focus-offset', '1px'))},`);
        lines.push(`    font_ui: ${rustList(fontStack(name, '--font-ui'))},`);
        lines.push(`    font_mono: ${rustList(fontStack(name, '--font-mono'))},`);
        lines.push('};');
        lines.push('');
    }
    lines.push('/// Theme-independent tokens from the shared `:root` block of styles.css.');
    lines.push('pub mod scale {');
    for (const [k, v] of shared) {
        const name = constName(k);
        const px = v.match(/^(-?[\d.]+)px$/);
        const ms = v.match(/^(\d+)ms$/);
        const int = v.match(/^(-?\d+)$/);
        const col = parseColor(v);
        if (px) lines.push(`    pub const ${name}: f32 = ${parseFloat(px[1]).toFixed(1).replace(/\.0$/, '.0')};`);
        else if (ms) lines.push(`    pub const ${name}_MS: u64 = ${ms[1]};`);
        else if (int) lines.push(`    pub const ${name}: i32 = ${int[1]};`);
        else if (col !== null) lines.push(`    pub const ${name}: u32 = ${hex(col)};`);
        // Anything else (focus-ring shorthand, font stacks) is composed in theme.rs.
    }
    lines.push('}');
    lines.push('');
    return lines.join('\n');
}

if (process.argv.includes('--check')) {
    const expected = generate();
    let actual = '';
    try {
        actual = readFileSync(outPath, 'utf8');
    } catch {
        console.error(`missing generated file: ${outPath}`);
        process.exit(1);
    }
    if (actual !== expected) {
        console.error('tokens.rs is stale — regenerate with: node gpui/tools/gen-theme.mjs');
        process.exit(1);
    }
    console.log(`tokens.rs matches styles.css (${colorFields.length} colour tokens × ${THEMES.length} themes)`);
} else {
    mkdirSync(dirname(outPath), { recursive: true });
    writeFileSync(outPath, generate());
    console.log(`wrote ${outPath} (${colorFields.length} colour tokens × ${THEMES.length} themes)`);
}
