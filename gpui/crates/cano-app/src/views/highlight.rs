//! Port of `src/renderer/src/utils/highlight.ts`: the hand-written diff tokenizer (Simple Dark scopes) and the
//! word-level change marks. The Vue version emits HTML spans; this one emits byte ranges tagged with a [`Tok`],
//! which the diff rows turn into GPUI text runs. Every pattern the tokenizer matches is ASCII, so scanning bytes
//! and slicing at the matched offsets always lands on UTF-8 boundaries.

use std::collections::{HashMap, HashSet};

use cano_core::git::diff::DiffLine;

/// Token classes (`.tok-*` in styles.css).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tok {
    Comment,
    String,
    Number,
    Keyword,
    Function,
    Param,
    Type,
    Support,
}

/// One coloured byte range of a line's content (the text after the diff prefix).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub tok: Tok,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TokState {
    pub block_comment: bool,
    pub html_comment: bool,
    pub html_string: bool,
    pub backtick: bool,
    pub param_depth: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Script,
    Template,
    Style,
    Json,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Generic,
    Css,
    Json,
    Python,
    Shell,
    Vue,
    Go,
    Rust,
    Java,
}

const KEYWORDS_JS: &[&str] = &[
    "const", "let", "var", "function", "return", "if", "else", "for", "while", "do", "switch", "case", "break",
    "continue", "new", "class", "extends", "import", "export", "from", "default", "async", "await", "try", "catch",
    "finally", "throw", "typeof", "instanceof", "in", "of", "delete", "void", "yield", "static", "get", "set",
    "interface", "type", "enum", "implements", "public", "private", "protected", "readonly", "as", "satisfies",
    "declare", "namespace",
];
const KEYWORDS_PY: &[&str] = &[
    "def", "return", "if", "elif", "else", "for", "while", "in", "import", "from", "class", "try", "except",
    "finally", "raise", "with", "as", "lambda", "pass", "break", "continue", "and", "or", "not", "is",
];
const KEYWORDS_SH: &[&str] = &[
    "if", "then", "else", "fi", "for", "do", "done", "while", "case", "esac", "function", "echo", "exit", "return",
    "local", "export", "source",
];
const KEYWORDS_GO: &[&str] = &[
    "package", "import", "func", "return", "if", "else", "for", "range", "switch", "case", "default", "break",
    "continue", "struct", "interface", "type", "map", "chan", "const", "var", "go", "defer", "select", "goto",
    "fallthrough", "iota",
];
const KEYWORDS_RUST: &[&str] = &[
    "fn", "return", "if", "else", "for", "while", "loop", "in", "match", "break", "continue", "struct", "enum",
    "impl", "trait", "type", "where", "use", "mod", "pub", "crate", "mut", "const", "static", "let", "move", "ref",
    "dyn", "async", "await", "unsafe", "extern", "as", "try", "yield", "union", "macro_rules",
];
const KEYWORDS_JAVA: &[&str] = &[
    "package", "import", "class", "interface", "enum", "extends", "implements", "return", "if", "else", "for",
    "while", "do", "switch", "case", "default", "break", "continue", "new", "try", "catch", "finally", "throw",
    "throws", "synchronized", "volatile", "transient", "static", "final", "abstract", "public", "private",
    "protected", "native", "strictfp", "assert", "instanceof", "var", "record", "sealed", "permits", "void", "int",
    "long", "short", "byte", "char", "float", "double", "boolean",
];
/// Simple Dark `constant` / `variable.language` (purple, coloured like numbers).
const CONSTANT_WORDS: &[&str] = &["true", "false", "null", "undefined", "NaN", "Infinity", "None", "True", "False", "nil", "NULL"];
/// Simple Dark `support.*` (cyan builtins).
const SUPPORT_PY: &[&str] = &[
    "print", "len", "range", "str", "int", "float", "bool", "list", "dict", "set", "tuple", "open", "enumerate", "zip",
    "min", "max", "sum", "abs", "repr", "type", "isinstance", "hasattr", "getattr", "setattr", "callable", "iter",
    "next", "object",
];
const SUPPORT_GO: &[&str] = &[
    "new", "make", "len", "cap", "append", "copy", "delete", "panic", "recover", "print", "println", "close", "clear",
    "min", "max",
];

fn mode_for(filename: &str) -> Mode {
    let ext = match filename.rfind('.') {
        Some(dot) => filename[dot + 1..].to_ascii_lowercase(),
        None => filename.to_ascii_lowercase(),
    };
    match ext.as_str() {
        "css" | "scss" | "less" => Mode::Css,
        "vue" => Mode::Vue,
        "json" | "jsonc" | "json5" => Mode::Json,
        "py" => Mode::Python,
        "go" => Mode::Go,
        "rs" => Mode::Rust,
        "java" => Mode::Java,
        "sh" | "bash" | "zsh" => Mode::Shell,
        _ if !filename.contains('.') => Mode::Shell,
        _ => Mode::Generic,
    }
}

/// Per-file tokenizer settings (`keywordsFor` / `supportsFor` / hash comments).
#[derive(Clone)]
pub struct Lang {
    keywords: HashSet<&'static str>,
    supports: HashSet<&'static str>,
    hash_comments: bool,
    initial_section: Section,
    sfc: bool,
}

impl Lang {
    pub fn for_file(filename: &str) -> Lang {
        let mode = mode_for(filename);
        let keywords = match mode {
            Mode::Python => KEYWORDS_PY,
            Mode::Shell => KEYWORDS_SH,
            Mode::Go => KEYWORDS_GO,
            Mode::Rust => KEYWORDS_RUST,
            Mode::Java => KEYWORDS_JAVA,
            _ => KEYWORDS_JS,
        };
        let supports: &[&str] = match mode {
            Mode::Python => SUPPORT_PY,
            Mode::Go => SUPPORT_GO,
            _ => &[],
        };
        let initial_section = match mode {
            Mode::Css => Section::Style,
            Mode::Json => Section::Json,
            Mode::Vue => Section::Other,
            _ => Section::Script,
        };
        Lang {
            keywords: keywords.iter().copied().collect(),
            supports: supports.iter().copied().collect(),
            hash_comments: matches!(mode, Mode::Python | Mode::Shell),
            initial_section,
            sfc: mode == Mode::Vue,
        }
    }
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b == b'$'
}

fn is_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$'
}

/// JS `\w`.
fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Collects spans with offsets relative to the original line content.
struct Out {
    spans: Vec<Span>,
    base: usize,
}

impl Out {
    fn push(&mut self, start: usize, end: usize, tok: Tok) {
        if end > start {
            self.spans.push(Span {
                start: self.base + start,
                end: self.base + end,
                tok,
            });
        }
    }
}

/// `findStringEnd`: index of the closing quote matching the one at `start`, honouring backslash escapes.
fn find_string_end(text: &[u8], start: usize) -> Option<usize> {
    let quote = text[start];
    let mut i = start + 1;
    while i < text.len() {
        if text[i] == b'\\' {
            i += 2;
            continue;
        }
        if text[i] == quote {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn word_tok(word: &str, after: &[u8], lang: &Lang) -> Option<Tok> {
    if lang.keywords.contains(word) {
        return Some(Tok::Keyword);
    }
    if matches!(word, "this" | "super" | "self" | "Self") || CONSTANT_WORDS.contains(&word) {
        return Some(Tok::Number);
    }
    if lang.supports.contains(word) {
        return Some(Tok::Support);
    }
    if word.as_bytes()[0].is_ascii_uppercase() {
        return Some(Tok::Type);
    }
    let next = after.iter().copied().find(|b| !b.is_ascii_whitespace());
    if next == Some(b'(') {
        return Some(Tok::Function);
    }
    None
}

/// String-aware forward match for the `)` closing the `(` at `open`.
fn match_paren(text: &[u8], open: usize) -> Option<usize> {
    let mut depth = 0i32;
    let mut quote: Option<u8> = None;
    let mut k = open;
    while k < text.len() {
        let c = text[k];
        if let Some(q) = quote {
            if c == b'\\' {
                k += 2;
                continue;
            }
            if c == q {
                quote = None;
            }
            k += 1;
            continue;
        }
        match c {
            b'"' | b'\'' | b'`' => quote = Some(c),
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(k);
                }
            }
            _ => {}
        }
        k += 1;
    }
    None
}

fn ends_with_word(text: &str, word: &str) -> bool {
    if !text.ends_with(word) {
        return false;
    }
    let before = text.len() - word.len();
    before == 0 || !is_word(text.as_bytes()[before - 1])
}

/// `isDefParen`: the `(` opens a definition parameter list (`function f(`, `def f(`, `= (`, `(a, b) =>`).
fn is_def_paren(text: &str, open: usize) -> bool {
    let before = &text[..open];
    let trimmed = before.trim_end();
    let def_words = ["function", "def", "func", "fn"];
    // `\b(?:function|def|func|fn)(?![\w$])\s*[\w$]*\s*$`
    if def_words.iter().any(|w| ends_with_word(trimmed, w)) {
        return true;
    }
    let without_name = trimmed.trim_end_matches(|c: char| c.is_ascii() && is_ident(c as u8));
    if without_name.len() < trimmed.len() && without_name.ends_with(|c: char| c.is_whitespace()) {
        let keyword_part = without_name.trim_end();
        if def_words.iter().any(|w| ends_with_word(keyword_part, w)) {
            return true;
        }
    }
    // `(?:^|[^=!<>|&?])=\s*(?:async\s+)?$`
    let mut rest = trimmed;
    if let Some(stripped) = rest.strip_suffix("async") {
        if before.ends_with(|c: char| c.is_whitespace()) && (stripped.is_empty() || stripped.ends_with(|c: char| c.is_whitespace())) {
            rest = stripped.trim_end();
        }
    }
    if let Some(stripped) = rest.strip_suffix('=') {
        let prev = stripped.as_bytes().last().copied();
        if !matches!(prev, Some(b'=' | b'!' | b'<' | b'>' | b'|' | b'&' | b'?')) {
            return true;
        }
    }
    if let Some(close) = match_paren(text.as_bytes(), open) {
        if text[close + 1..].trim_start().starts_with("=>") {
            return true;
        }
    }
    false
}

/// `NUMBER_PATTERN` at `i` (hex/binary/octal/decimal with `_`, fraction, exponent, BigInt `n`); returns the end.
fn number_end(text: &[u8], i: usize) -> usize {
    let len = text.len();
    if text[i] == b'0' && i + 1 < len {
        let radix_digits: Option<fn(u8) -> bool> = match text[i + 1] {
            b'x' | b'X' => Some(|b: u8| b.is_ascii_hexdigit() || b == b'_'),
            b'b' | b'B' => Some(|b: u8| b == b'0' || b == b'1' || b == b'_'),
            b'o' | b'O' => Some(|b: u8| (b'0'..=b'7').contains(&b) || b == b'_'),
            _ => None,
        };
        if let Some(valid) = radix_digits {
            let mut j = i + 2;
            while j < len && valid(text[j]) {
                j += 1;
            }
            if j > i + 2 {
                if j < len && text[j] == b'n' {
                    j += 1;
                }
                return j;
            }
        }
    }
    let digits = |mut j: usize| {
        while j < len && (text[j].is_ascii_digit() || text[j] == b'_') {
            j += 1;
        }
        j
    };
    let mut j = digits(i + 1);
    if j + 1 < len && text[j] == b'.' && text[j + 1].is_ascii_digit() {
        j = digits(j + 2);
    }
    if j < len && (text[j] == b'e' || text[j] == b'E') {
        let mut k = j + 1;
        if k < len && (text[k] == b'+' || text[k] == b'-') {
            k += 1;
        }
        if k < len && text[k].is_ascii_digit() {
            j = digits(k + 1);
        }
    }
    if j < len && text[j] == b'n' {
        j += 1;
    }
    j
}

/// `REGEX_PATTERN` at `i` (`/(?:[^\\/\n[]|\\.|\[[^\]\n]*])+\/[gimsuy]*`); returns the end.
fn regex_end(text: &[u8], i: usize) -> Option<usize> {
    let len = text.len();
    let mut j = i + 1;
    let body_start = j;
    loop {
        if j >= len {
            return None;
        }
        match text[j] {
            b'/' => break,
            b'\\' => {
                if j + 1 >= len {
                    return None;
                }
                j += 2;
            }
            b'[' => {
                let mut k = j + 1;
                while k < len && text[k] != b']' {
                    k += 1;
                }
                if k >= len {
                    return None;
                }
                j = k + 1;
            }
            _ => j += 1,
        }
    }
    if j == body_start {
        return None;
    }
    j += 1;
    while j < len && b"gimsuy".contains(&text[j]) {
        j += 1;
    }
    Some(j)
}

const REGEX_PREV_KEYWORDS: &[&str] = &[
    "return", "typeof", "instanceof", "in", "of", "new", "delete", "void", "throw", "case", "do", "else", "yield", "await",
];

/// `renderTemplate`: a complete backtick string with `${…}` code holes.
fn render_template(raw: &str, base: usize, out: &mut Out, lang: &Lang) {
    let bytes = raw.as_bytes();
    let mut idx = 0;
    while idx < raw.len() {
        let Some(rel) = raw[idx..].find("${") else {
            out.push(idx, raw.len(), Tok::String);
            break;
        };
        let start = idx + rel;
        out.push(idx, start, Tok::String);
        let mut depth = 1;
        let mut k = start + 2;
        let mut quote: Option<u8> = None;
        while k < bytes.len() && depth > 0 {
            let c = bytes[k];
            if let Some(q) = quote {
                if c == b'\\' {
                    k += 2;
                    continue;
                }
                if c == q {
                    quote = None;
                }
                k += 1;
                continue;
            }
            match c {
                b'"' | b'\'' | b'`' => quote = Some(c),
                b'{' => depth += 1,
                b'}' => depth -= 1,
                _ => {}
            }
            k += 1;
        }
        let k = k.min(bytes.len());
        let closed = depth == 0;
        let inner_end = if closed { k - 1 } else { raw.len() };
        let mut tmp = TokState::default();
        let saved = out.base;
        out.base = base + start + 2;
        render_script(&raw[start + 2..inner_end], &mut tmp, lang, out);
        out.base = saved;
        idx = k;
    }
}

fn render_script(content: &str, state: &mut TokState, lang: &Lang, out: &mut Out) {
    let base = out.base;
    let mut rest_start = 0;
    if state.block_comment {
        match content.find("*/") {
            None => {
                out.push(0, content.len(), Tok::Comment);
                return;
            }
            Some(end) => {
                out.push(0, end + 2, Tok::Comment);
                rest_start = end + 2;
                state.block_comment = false;
            }
        }
    }
    if state.backtick {
        match content[rest_start..].find('`') {
            None => {
                out.push(rest_start, content.len(), Tok::String);
                return;
            }
            Some(rel) => {
                out.push(rest_start, rest_start + rel + 1, Tok::String);
                rest_start += rel + 1;
                state.backtick = false;
            }
        }
    }
    let rest = &content[rest_start..];
    let bytes = rest.as_bytes();
    let off = rest_start;
    let mut param_depth = state.param_depth;
    let mut i = 0;
    while i < bytes.len() {
        let ch = bytes[i];
        let next = bytes.get(i + 1).copied();
        if (lang.hash_comments && ch == b'#' && next != Some(b'{')) || (ch == b'/' && next == Some(b'/')) {
            out.push(off + i, off + bytes.len(), Tok::Comment);
            break;
        }
        if ch == b'/' && next == Some(b'*') {
            match rest[i + 2..].find("*/") {
                None => {
                    out.push(off + i, off + bytes.len(), Tok::Comment);
                    state.block_comment = true;
                    break;
                }
                Some(rel) => {
                    let end = i + 2 + rel + 2;
                    out.push(off + i, off + end, Tok::Comment);
                    i = end;
                    continue;
                }
            }
        }
        if ch == b'"' || ch == b'\'' || ch == b'`' {
            match find_string_end(bytes, i) {
                None => {
                    out.push(off + i, off + bytes.len(), Tok::String);
                    if ch == b'`' {
                        state.backtick = true;
                    }
                    break;
                }
                Some(end) => {
                    let raw = &rest[i..=end];
                    if ch == b'`' && raw.contains("${") {
                        let saved = out.base;
                        out.base = base + off + i;
                        render_template(raw, base + off + i, out, lang);
                        out.base = saved;
                    } else {
                        out.push(off + i, off + end + 1, Tok::String);
                    }
                    i = end + 1;
                    continue;
                }
            }
        }
        if ch == b'/' {
            let prev = rest[..i].trim_end();
            let prev_ch = prev.as_bytes().last().copied();
            let value_expected = match prev_ch {
                None => true,
                Some(c) => b"=(:,[!&|?{};".contains(&c) || REGEX_PREV_KEYWORDS.iter().any(|w| ends_with_word(prev, w)),
            };
            if value_expected {
                if let Some(end) = regex_end(bytes, i) {
                    if end - i > 2 {
                        out.push(off + i, off + end, Tok::Function);
                        i = end;
                        continue;
                    }
                }
            }
        }
        if ch.is_ascii_digit() && !(i > 0 && is_ident(bytes[i - 1])) {
            let end = number_end(bytes, i);
            out.push(off + i, off + end, Tok::Number);
            i = end;
            continue;
        }
        if is_ident_start(ch) {
            let mut j = i + 1;
            while j < bytes.len() && is_ident(bytes[j]) {
                j += 1;
            }
            let word = &rest[i..j];
            let is_param = param_depth > 0
                && !lang.keywords.contains(word)
                && !lang.supports.contains(word)
                && !CONSTANT_WORDS.contains(&word)
                && !matches!(word, "this" | "super" | "self" | "Self")
                && !word.as_bytes()[0].is_ascii_uppercase();
            if is_param {
                out.push(off + i, off + j, Tok::Param);
            } else if let Some(tok) = word_tok(word, &bytes[j..], lang) {
                out.push(off + i, off + j, tok);
            }
            i = j;
            continue;
        }
        if ch == b'(' {
            if param_depth == 0 && is_def_paren(rest, i) {
                param_depth = 1;
            } else if param_depth > 0 {
                param_depth += 1;
            }
        } else if ch == b')' && param_depth > 0 {
            param_depth -= 1;
        }
        i += 1;
    }
    state.param_depth = param_depth;
}

// ---- CSS ----------------------------------------------------------------------------------------------------------

/// A JS `\b` between `bytes[at - 1]` and `bytes[at]`.
fn word_boundary(bytes: &[u8], at: usize) -> bool {
    let before = at > 0 && is_word(bytes[at - 1]);
    let after = at < bytes.len() && is_word(bytes[at]);
    before != after
}

fn quoted_end(bytes: &[u8], i: usize) -> Option<usize> {
    let quote = bytes[i];
    let mut j = i + 1;
    while j < bytes.len() {
        if bytes[j] == b'\\' {
            j += 2;
            continue;
        }
        if bytes[j] == quote {
            return Some(j + 1);
        }
        j += 1;
    }
    None
}

fn css_ident_run(bytes: &[u8], mut j: usize) -> usize {
    while j < bytes.len() && (is_word(bytes[j]) || bytes[j] == b'-') {
        j += 1;
    }
    j
}

const CSS_UNITS: &[&str] = &[
    "px", "em", "rem", "ex", "ch", "vh", "vw", "vmin", "vmax", "%", "s", "ms", "deg", "grad", "rad", "turn", "fr", "pt", "pc",
    "in", "cm", "mm", "q",
];

/// `-?\d*\.?\d+(unit)?\b` at `i`, with the regex's backtracking reduced to the cases that matter.
fn css_number_end(bytes: &[u8], i: usize) -> Option<usize> {
    let len = bytes.len();
    let mut j = i;
    if bytes[j] == b'-' {
        j += 1;
    }
    let int_start = j;
    while j < len && bytes[j].is_ascii_digit() {
        j += 1;
    }
    let int_end = j;
    let mut candidates: Vec<usize> = Vec::new();
    if j + 1 < len && bytes[j] == b'.' && bytes[j + 1].is_ascii_digit() {
        let mut k = j + 1;
        while k < len && bytes[k].is_ascii_digit() {
            k += 1;
        }
        candidates.push(k);
    }
    if int_end > int_start {
        candidates.push(int_end);
    }
    for end in candidates {
        for unit in CSS_UNITS {
            if bytes[end..].starts_with(unit.as_bytes()) && word_boundary(bytes, end + unit.len()) {
                return Some(end + unit.len());
            }
        }
        if word_boundary(bytes, end) {
            return Some(end);
        }
    }
    None
}

fn css_hex_end(bytes: &[u8], i: usize) -> Option<usize> {
    let mut run = 0;
    while i + 1 + run < bytes.len() && bytes[i + 1 + run].is_ascii_hexdigit() {
        run += 1;
    }
    [8usize, 6, 4, 3]
        .into_iter()
        .filter(|n| *n <= run)
        .map(|n| i + 1 + n)
        .find(|end| word_boundary(bytes, *end))
}

fn css_values(code: &str, offset: usize, out: &mut Out) {
    let bytes = code.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            if let Some(rel) = code[i + 2..].find("*/") {
                let end = i + 2 + rel + 2;
                out.push(offset + i, offset + end, Tok::Comment);
                i = end;
                continue;
            }
        }
        if b == b'"' || b == b'\'' {
            if let Some(end) = quoted_end(bytes, i) {
                out.push(offset + i, offset + end, Tok::String);
                i = end;
                continue;
            }
        }
        if b == b'-' && bytes.get(i + 1) == Some(&b'-') {
            let end = css_ident_run(bytes, i + 2);
            if end > i + 2 {
                out.push(offset + i, offset + end, Tok::Keyword);
                i = end;
                continue;
            }
        }
        if code[i..].starts_with("!important") {
            out.push(offset + i, offset + i + 10, Tok::Keyword);
            i += 10;
            continue;
        }
        if b == b'#' {
            if let Some(end) = css_hex_end(bytes, i) {
                out.push(offset + i, offset + end, Tok::Number);
                i = end;
                continue;
            }
        }
        if b == b'-' || b == b'.' || b.is_ascii_digit() {
            if let Some(end) = css_number_end(bytes, i) {
                out.push(offset + i, offset + end, Tok::Number);
                i = end;
                continue;
            }
        }
        if b.is_ascii_alphabetic() || b == b'_' || b == b'-' {
            let end = css_ident_run(bytes, i + 1);
            if code[end..].trim_start().starts_with('(') {
                out.push(offset + i, offset + end, Tok::Support);
            }
            i = end;
            continue;
        }
        i += 1;
    }
}

fn css_selector(code: &str, offset: usize, out: &mut Out) {
    let bytes = code.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            if let Some(rel) = code[i + 2..].find("*/") {
                let end = i + 2 + rel + 2;
                out.push(offset + i, offset + end, Tok::Comment);
                i = end;
                continue;
            }
        }
        if b == b'"' || b == b'\'' {
            if let Some(end) = quoted_end(bytes, i) {
                out.push(offset + i, offset + end, Tok::String);
                i = end;
                continue;
            }
        }
        if b == b':' {
            let start = if bytes.get(i + 1) == Some(&b':') { i + 2 } else { i + 1 };
            let end = css_ident_run(bytes, start);
            if end > start {
                out.push(offset + i, offset + end, Tok::Keyword);
                i = end;
                continue;
            }
        }
        if b == b'.' || b == b'#' {
            let end = css_ident_run(bytes, i + 1);
            if end > i + 1 {
                out.push(offset + i, offset + end, Tok::Type);
                i = end;
                continue;
            }
        }
        if b == b'@' {
            let end = css_ident_run(bytes, i + 1);
            if end > i + 1 {
                out.push(offset + i, offset + end, Tok::Keyword);
                i = end;
                continue;
            }
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let end = css_ident_run(bytes, i + 1);
            out.push(offset + i, offset + end, Tok::Keyword);
            i = end;
            continue;
        }
        i += 1;
    }
}

fn is_css_declaration_start(code: &str) -> Option<(usize, usize, usize)> {
    // `^(\s*)([-\w]+)(\s*:)`
    let bytes = code.as_bytes();
    let lead = code.len() - code.trim_start().len();
    let name_end = css_ident_run(bytes, lead);
    if name_end == lead {
        return None;
    }
    let after = &code[name_end..];
    let colon = after.len() - after.trim_start().len();
    if after[colon..].starts_with(':') {
        Some((lead, name_end, name_end + colon + 1))
    } else {
        None
    }
}

fn highlight_css(code: &str, out: &mut Out) {
    let trimmed = code.trim();
    if trimmed.contains('{') || trimmed.contains('}') {
        css_selector(code, 0, out);
    } else if let Some((lead, name_end, decl_end)) = is_css_declaration_start(code) {
        out.push(lead, name_end, Tok::Support);
        css_values(&code[decl_end..], decl_end, out);
    } else {
        css_values(code, 0, out);
    }
}

fn render_style(content: &str, state: &mut TokState, out: &mut Out) {
    let mut start = 0;
    if state.block_comment {
        match content.find("*/") {
            None => {
                out.push(0, content.len(), Tok::Comment);
                return;
            }
            Some(end) => {
                out.push(0, end + 2, Tok::Comment);
                start = end + 2;
                state.block_comment = false;
            }
        }
    }
    let rest = &content[start..];
    let saved = out.base;
    out.base = saved + start;
    if let Some(open) = rest.find("/*") {
        if !rest[open + 2..].contains("*/") {
            state.block_comment = true;
            highlight_css(&rest[..open], out);
            out.push(open, rest.len(), Tok::Comment);
            out.base = saved;
            return;
        }
    }
    highlight_css(rest, out);
    out.base = saved;
}

// ---- HTML / Vue template ---------------------------------------------------------------------------------------------

fn html_name_run(bytes: &[u8], mut j: usize) -> usize {
    while j < bytes.len() && (is_word(bytes[j]) || bytes[j] == b'-') {
        j += 1;
    }
    j
}

/// `(?=\s*=)` at `j`.
fn followed_by_equals(code: &str, j: usize) -> bool {
    code[j..].trim_start().starts_with('=')
}

fn render_html(content: &str, state: &mut TokState, out: &mut Out) {
    let mut start = 0;
    if state.html_comment {
        match content.find("-->") {
            None => {
                out.push(0, content.len(), Tok::Comment);
                return;
            }
            Some(end) => {
                out.push(0, end + 3, Tok::Comment);
                start = end + 3;
                state.html_comment = false;
            }
        }
    }
    if state.html_string {
        let bytes = content.as_bytes();
        let mut i = start;
        let mut end = None;
        while i < bytes.len() {
            if bytes[i] == b'\\' {
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                end = Some(i);
                break;
            }
            i += 1;
        }
        match end {
            None => {
                out.push(start, content.len(), Tok::String);
                return;
            }
            Some(end) => {
                out.push(start, end + 1, Tok::String);
                state.html_string = false;
                let saved = out.base;
                out.base = saved + end + 1;
                render_html(&content[end + 1..], state, out);
                out.base = saved;
                return;
            }
        }
    }
    let rest = &content[start..];
    let saved = out.base;
    out.base = saved + start;
    if let Some(open) = rest.find("<!--") {
        if !rest[open + 4..].contains("-->") {
            state.html_comment = true;
            render_html(&rest[..open], state, out);
            out.push(open, rest.len(), Tok::Comment);
            out.base = saved;
            return;
        }
    }
    let bytes = rest.as_bytes();
    let mut i = 0;
    let mut last = 0;
    while i < bytes.len() {
        let b = bytes[i];
        let mut matched: Option<(usize, Option<Tok>)> = None;
        if rest[i..].starts_with("<!--") {
            if let Some(rel) = rest[i + 4..].find("-->") {
                matched = Some((i + 4 + rel + 3, Some(Tok::Comment)));
            }
        }
        if matched.is_none() && b == b'<' {
            let name_start = if bytes.get(i + 1) == Some(&b'/') { i + 2 } else { i + 1 };
            let end = html_name_run(bytes, name_start);
            if end > name_start {
                matched = Some((end, Some(Tok::Keyword)));
            }
        }
        if matched.is_none() && (b == b'"' || b == b'\'') {
            if let Some(end) = quoted_end(bytes, i) {
                matched = Some((end, Some(Tok::String)));
            }
        }
        if matched.is_none() && (b == b'@' || b == b':' || b == b'#') {
            let mut end = i + 1;
            while end < bytes.len() && (is_word(bytes[end]) || matches!(bytes[end], b'.' | b':' | b'-')) {
                end += 1;
            }
            if end > i + 1 && followed_by_equals(rest, end) {
                matched = Some((end, Some(Tok::Keyword)));
            }
        }
        if matched.is_none() && rest[i..].starts_with("v-") {
            let mut end = i + 2;
            while end < bytes.len() && (is_word(bytes[end]) || matches!(bytes[end], b':' | b'-')) {
                end += 1;
            }
            if end > i + 2 {
                matched = Some((end, Some(Tok::Keyword)));
            }
        }
        if matched.is_none() && (is_word(b) || b == b'-') {
            let end = html_name_run(bytes, i);
            if followed_by_equals(rest, end) {
                matched = Some((end, Some(Tok::Type)));
            }
        }
        if matched.is_none() && b == b'/' && bytes.get(i + 1) == Some(&b'>') {
            matched = Some((i + 2, None));
        }
        if matched.is_none() && b == b'>' {
            matched = Some((i + 1, None));
        }
        match matched {
            Some((end, tok)) => {
                if let Some(tok) = tok {
                    out.push(i, end, tok);
                }
                i = end;
                last = end;
            }
            None => i += 1,
        }
    }
    // An unterminated attribute string before the tag closes continues on the next line.
    let tail = &rest[last..];
    let before_close = match tail.find('>') {
        Some(gt) => &tail[..gt],
        None => tail,
    };
    if let Some(q) = before_close.find('"') {
        state.html_string = true;
        out.push(last + q, rest.len(), Tok::String);
    }
    out.base = saved;
}

// ---- JSON -----------------------------------------------------------------------------------------------------------

fn highlight_json(code: &str, out: &mut Out) {
    let bytes = code.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            let mut j = i + 1;
            let mut end = None;
            while j < bytes.len() {
                if bytes[j] == b'\\' {
                    j += 2;
                    continue;
                }
                if bytes[j] == b'"' {
                    end = Some(j + 1);
                    break;
                }
                j += 1;
            }
            if let Some(end) = end {
                let is_key = code[end..].trim_start().starts_with(':');
                out.push(i, end, if is_key { Tok::Support } else { Tok::String });
                i = end;
                continue;
            }
        }
        if b == b'-' || b.is_ascii_digit() {
            let mut j = if b == b'-' { i + 1 } else { i };
            let digits_start = j;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j > digits_start {
                if j + 1 < bytes.len() && bytes[j] == b'.' && bytes[j + 1].is_ascii_digit() {
                    j += 1;
                    while j < bytes.len() && bytes[j].is_ascii_digit() {
                        j += 1;
                    }
                }
                if j < bytes.len() && (bytes[j] == b'e' || bytes[j] == b'E') {
                    let mut k = j + 1;
                    if k < bytes.len() && (bytes[k] == b'+' || bytes[k] == b'-') {
                        k += 1;
                    }
                    if k < bytes.len() && bytes[k].is_ascii_digit() {
                        while k < bytes.len() && bytes[k].is_ascii_digit() {
                            k += 1;
                        }
                        j = k;
                    }
                }
                if word_boundary(bytes, j) {
                    out.push(i, j, Tok::Number);
                    i = j;
                    continue;
                }
            }
        }
        if word_boundary(bytes, i) {
            if let Some(word) = ["true", "false", "null"]
                .into_iter()
                .find(|w| code[i..].starts_with(w) && word_boundary(bytes, i + w.len()))
            {
                out.push(i, i + word.len(), Tok::Keyword);
                i += word.len();
                continue;
            }
        }
        i += 1;
    }
}

// ---- public API -----------------------------------------------------------------------------------------------------

fn render_segment(content: &str, section: Section, state: &mut TokState, lang: &Lang, out: &mut Out) {
    if content.is_empty() {
        return;
    }
    match section {
        Section::Template => render_html(content, state, out),
        Section::Style => render_style(content, state, out),
        Section::Json => highlight_json(content, out),
        Section::Script => render_script(content, state, lang, out),
        Section::Other => {}
    }
}

/// Token spans for one line's content, starting from a recorded tokenizer context (`highlightLineAt`).
pub fn highlight(content: &str, section: Section, state: TokState, lang: &Lang) -> Vec<Span> {
    let mut state = state;
    let mut out = Out { spans: Vec::new(), base: 0 };
    render_segment(content, section, &mut state, lang, &mut out);
    out.spans
}

/// Token spans for a standalone line (`highlightLine`); only the tests use it — the diff highlights through `line_contexts`.
#[cfg(test)]
fn highlight_line(code: &str, filename: &str) -> Vec<Span> {
    let lang = Lang::for_file(filename);
    highlight(code, lang.initial_section, TokState::default(), &lang)
}

/// The tokenizer context in force before each diff line (`computeLineStates`): one sequential pass that carries
/// block comments, template strings and Vue SFC sections across lines, so rows can be highlighted lazily.
pub fn line_contexts(lines: &[DiffLine], lang: &Lang) -> Vec<(Section, TokState)> {
    let mut state = TokState::default();
    let mut section = lang.initial_section;
    let mut tagged = !lang.sfc;
    let mut contexts = Vec::with_capacity(lines.len());
    for line in lines {
        let content = line.text.get(1..).unwrap_or("");
        let mut initial = section;
        let before = state;
        if line.kind != "hunk" && line.kind != "meta" && !content.is_empty() {
            if lang.sfc {
                if let Some(open) = sfc_open(content) {
                    initial = Section::Template;
                    section = open;
                    tagged = true;
                } else if sfc_close(content) {
                    initial = Section::Template;
                    section = Section::Other;
                    tagged = true;
                } else if !tagged {
                    initial = if state.html_string || state.html_comment {
                        Section::Template
                    } else {
                        guess_sfc_section(content)
                    };
                    section = initial;
                }
            }
            let mut out = Out { spans: Vec::new(), base: 0 };
            render_segment(content, initial, &mut state, lang, &mut out);
        }
        contexts.push((initial, before));
    }
    contexts
}

fn sfc_open(content: &str) -> Option<Section> {
    for (tag, section) in [("template", Section::Template), ("script", Section::Script), ("style", Section::Style)] {
        if let Some(rest) = content.strip_prefix('<').and_then(|r| r.strip_prefix(tag)) {
            if rest.is_empty() || !is_word(rest.as_bytes()[0]) {
                return Some(section);
            }
        }
    }
    None
}

fn sfc_close(content: &str) -> bool {
    ["template", "script", "style"].iter().any(|tag| {
        content
            .strip_prefix("</")
            .and_then(|r| r.strip_prefix(tag))
            .is_some_and(|r| r.trim_start() == ">" || r.trim_start().starts_with('>'))
    })
}

fn guess_sfc_section(content: &str) -> Section {
    let t = content.trim();
    if t.starts_with('<') || t == "\">" {
        return Section::Template;
    }
    let bytes = t.as_bytes();
    // `^[\w@:#.-]+=["']`
    let mut j = 0;
    while j < bytes.len() && (is_word(bytes[j]) || matches!(bytes[j], b'@' | b':' | b'#' | b'.' | b'-')) {
        j += 1;
    }
    if j > 0 && bytes.get(j) == Some(&b'=') && matches!(bytes.get(j + 1), Some(b'"' | b'\'')) {
        return Section::Template;
    }
    // `^v-[\w:-]+(?!=)` (the regex backtracks, so only a one-character run right before `=` fails)
    if let Some(rest) = t.strip_prefix("v-") {
        let rb = rest.as_bytes();
        let mut run = 0;
        while run < rb.len() && (is_word(rb[run]) || matches!(rb[run], b':' | b'-')) {
            run += 1;
        }
        if run >= 2 || (run == 1 && rb.get(1) != Some(&b'=')) {
            return Section::Template;
        }
    }
    // `^[-\w-]+\s*:` without `=>` or `?`
    let name_end = css_ident_run(bytes, 0);
    if name_end > 0 && t[name_end..].trim_start().starts_with(':') && !t.contains("=>") && !t.contains('?') {
        return Section::Style;
    }
    if (t.starts_with('.') || t.starts_with('#')) && css_ident_run(bytes, 1) > 1 {
        return Section::Style;
    }
    if t.starts_with("--") {
        let end = css_ident_run(bytes, 2);
        if end > 2 && t[end..].trim_start().starts_with(':') {
            return Section::Style;
        }
    }
    Section::Script
}

// ---- word-level change marks (`markChangedLines`) ---------------------------------------------------------------------

struct DiffToken<'a> {
    text: &'a str,
    start: usize,
    end: usize,
    weight: f64,
}

const MAX_DIFF_TOKENS: usize = 256;
const MAX_DIFF_WINDOW_TOKENS: usize = 512;
const MAX_MATCH_LINES: usize = 250;
const MAX_MATCH_PAIRS: usize = 12_000;
const CHAR_WEIGHT: f64 = 0.3;
const TOKEN_WEIGHT: f64 = 1.0;
const MIN_LINE_SIMILARITY: f64 = 0.4;

fn weighty(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// `/\s+|[\p{L}\p{N}_$]+|[^\s\p{L}\p{N}_$]/gu`
fn diff_tokens(text: &str) -> Vec<DiffToken<'_>> {
    let mut tokens = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some((start, c)) = chars.next() {
        let mut end = start + c.len_utf8();
        if c.is_whitespace() {
            while let Some(&(i, n)) = chars.peek() {
                if !n.is_whitespace() {
                    break;
                }
                end = i + n.len_utf8();
                chars.next();
            }
        } else if weighty(c) {
            while let Some(&(i, n)) = chars.peek() {
                if !weighty(n) {
                    break;
                }
                end = i + n.len_utf8();
                chars.next();
            }
        }
        let piece = &text[start..end];
        let weight = piece.chars().map(|ch| if weighty(ch) { TOKEN_WEIGHT } else { CHAR_WEIGHT }).sum();
        tokens.push(DiffToken {
            text: piece,
            start,
            end,
            weight,
        });
    }
    tokens
}

fn merge_ranges(ranges: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (start, end) in ranges {
        match merged.last_mut() {
            Some(previous) if start <= previous.1 => previous.1 = previous.1.max(end),
            _ if end > start => merged.push((start, end)),
            _ => {}
        }
    }
    merged
}

struct Substitution {
    similarity: f64,
    old: Vec<(usize, usize)>,
    new: Vec<(usize, usize)>,
}

fn substitute_lines(old: &[DiffToken], new: &[DiffToken], threshold: f64, old_delta: usize, new_delta: usize) -> Substitution {
    let old_weight: f64 = old.iter().map(|t| t.weight).sum();
    let new_weight: f64 = new.iter().map(|t| t.weight).sum();
    let denominator = old_weight.max(new_weight);
    let width = new.len() + 1;
    let mut lcs = vec![0u16; (old.len() + 1) * width];
    for oi in 1..=old.len() {
        for ni in 1..=new.len() {
            lcs[oi * width + ni] = if old[oi - 1].text == new[ni - 1].text {
                lcs[(oi - 1) * width + ni - 1] + 1
            } else {
                lcs[(oi - 1) * width + ni].max(lcs[oi * width + ni - 1])
            };
        }
    }
    let mut matched_old = vec![false; old.len()];
    let mut matched_new = vec![false; new.len()];
    let mut unchanged = 0.0;
    let (mut oi, mut ni) = (old.len(), new.len());
    while oi > 0 && ni > 0 {
        if old[oi - 1].text == new[ni - 1].text {
            matched_old[oi - 1] = true;
            matched_new[ni - 1] = true;
            unchanged += old[oi - 1].weight;
            oi -= 1;
            ni -= 1;
        } else if lcs[(oi - 1) * width + ni] >= lcs[oi * width + ni - 1] {
            oi -= 1;
        } else {
            ni -= 1;
        }
    }
    let similarity = if denominator > 0.0 { unchanged / denominator } else { 0.0 };
    if similarity <= threshold {
        return Substitution {
            similarity,
            old: Vec::new(),
            new: Vec::new(),
        };
    }
    let unmatched = |tokens: &[DiffToken], matched: &[bool], delta: usize| {
        merge_ranges(
            tokens
                .iter()
                .zip(matched)
                .filter(|(_, m)| !**m)
                .map(|(t, _)| (t.start + delta, t.end + delta))
                .collect(),
        )
    };
    Substitution {
        similarity,
        old: unmatched(old, &matched_old, old_delta),
        new: unmatched(new, &matched_new, new_delta),
    }
}

/// Byte-offset window around the changed region (`diffWindow`), or `None` when the whole lines differ.
fn diff_window(old: &str, new: &str) -> Option<(usize, usize, usize, usize)> {
    let ob = old.as_bytes();
    let nb = new.as_bytes();
    let min_len = ob.len().min(nb.len());
    let mut prefix = 0;
    while prefix < min_len && ob[prefix] == nb[prefix] {
        prefix += 1;
    }
    while prefix > 0 && !(old.is_char_boundary(prefix) && new.is_char_boundary(prefix)) {
        prefix -= 1;
    }
    let suffix_limit = min_len - prefix;
    let mut suffix = 0;
    while suffix < suffix_limit && ob[ob.len() - 1 - suffix] == nb[nb.len() - 1 - suffix] {
        suffix += 1;
    }
    while suffix > 0 && !(old.is_char_boundary(ob.len() - suffix) && new.is_char_boundary(nb.len() - suffix)) {
        suffix -= 1;
    }
    let old_fragment = ob.len() - prefix - suffix;
    let new_fragment = nb.len() - prefix - suffix;
    if old_fragment == 0 || new_fragment == 0 {
        return None;
    }
    let margin = old_fragment.max(new_fragment).div_ceil(2);
    let floor_boundary = |text: &str, mut at: usize| {
        while at > 0 && !text.is_char_boundary(at) {
            at -= 1;
        }
        at
    };
    let ceil_boundary = |text: &str, mut at: usize| {
        while at < text.len() && !text.is_char_boundary(at) {
            at += 1;
        }
        at
    };
    let old_start = floor_boundary(old, prefix.saturating_sub(margin));
    let old_end = ceil_boundary(old, (ob.len() - suffix + margin).min(ob.len()));
    let new_start = floor_boundary(new, prefix.saturating_sub(margin));
    let new_end = ceil_boundary(new, (nb.len() - suffix + margin).min(nb.len()));
    Some((old_start, old_end, new_start, new_end))
}

fn line_similarity(old: &str, new: &str, old_tokens: Option<&[DiffToken]>, new_tokens: Option<&[DiffToken]>, threshold: f64) -> Substitution {
    let empty = Substitution {
        similarity: 0.0,
        old: Vec::new(),
        new: Vec::new(),
    };
    let (old_len, new_len) = (old.chars().count(), new.chars().count());
    let max_len = old_len.max(new_len);
    if max_len == 0 || old_len.min(new_len) as f64 / max_len as f64 <= threshold {
        return empty;
    }
    if let (Some(o), Some(n)) = (old_tokens, new_tokens) {
        return substitute_lines(o, n, threshold, 0, 0);
    }
    if let Some((os, oe, ns, ne)) = diff_window(old, new) {
        let (of, nf) = (&old[os..oe], &new[ns..ne]);
        let (ol, nl) = (of.chars().count(), nf.chars().count());
        if (ol.min(nl) as f64 / ol.max(nl).max(1) as f64) <= threshold {
            return empty;
        }
        let ot = diff_tokens(of);
        let nt = diff_tokens(nf);
        if ot.len() <= MAX_DIFF_WINDOW_TOKENS && nt.len() <= MAX_DIFF_WINDOW_TOKENS {
            return substitute_lines(&ot, &nt, threshold, os, ns);
        }
    }
    empty
}

/// Pairs deleted lines with their most similar added lines in one del/add block and returns the byte ranges that
/// differ, keyed by line index into `lines` (`markChangedLines`). Unrelated pairs get no marks.
pub fn mark_changed_lines(lines: &[DiffLine], deleted: &[usize], added: &[usize]) -> HashMap<usize, Vec<(usize, usize)>> {
    let mut marks = HashMap::new();
    if deleted.is_empty() || added.is_empty() {
        return marks;
    }
    if deleted.len() > MAX_MATCH_LINES || added.len() > MAX_MATCH_LINES || deleted.len() * added.len() > MAX_MATCH_PAIRS {
        return marks;
    }
    let content = |i: usize| lines[i].text.get(1..).unwrap_or("");
    let tokens: HashMap<usize, Vec<DiffToken>> = deleted
        .iter()
        .chain(added)
        .filter_map(|&i| {
            let t = diff_tokens(content(i));
            (t.len() <= MAX_DIFF_TOKENS).then_some((i, t))
        })
        .collect();
    let mut taken: HashSet<usize> = HashSet::new();
    for &del in deleted {
        let mut best: Option<(usize, Substitution)> = None;
        let mut best_similarity = MIN_LINE_SIMILARITY;
        for &add in added {
            if taken.contains(&add) {
                continue;
            }
            let result = line_similarity(
                content(del),
                content(add),
                tokens.get(&del).map(Vec::as_slice),
                tokens.get(&add).map(Vec::as_slice),
                best_similarity,
            );
            if result.similarity > best_similarity {
                best_similarity = result.similarity;
                best = Some((add, result));
            }
        }
        if let Some((add, result)) = best {
            if !result.old.is_empty() || !result.new.is_empty() {
                taken.insert(add);
                marks.insert(del, result.old);
                marks.insert(add, result.new);
            }
        }
    }
    marks
}

/// Word marks for a whole diff: every del run followed by an add run is one block.
pub fn compute_marks(lines: &[DiffLine]) -> HashMap<usize, Vec<(usize, usize)>> {
    let mut marks = HashMap::new();
    let mut i = 0;
    while i < lines.len() {
        if lines[i].kind != "del" {
            i += 1;
            continue;
        }
        let del_start = i;
        while i < lines.len() && lines[i].kind == "del" {
            i += 1;
        }
        let add_start = i;
        while i < lines.len() && lines[i].kind == "add" {
            i += 1;
        }
        let deleted: Vec<usize> = (del_start..add_start).collect();
        let added: Vec<usize> = (add_start..i).collect();
        marks.extend(mark_changed_lines(lines, &deleted, &added));
    }
    marks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(kind: &'static str, text: &str) -> DiffLine {
        DiffLine {
            kind,
            old_no: None,
            new_no: None,
            text: text.to_string(),
        }
    }

    fn toks(spans: &[Span], code: &str) -> Vec<(String, Tok)> {
        spans.iter().map(|s| (code[s.start..s.end].to_string(), s.tok)).collect()
    }

    #[test]
    fn keywords_get_token_spans() {
        let code = "const x = 1";
        let spans = highlight_line(code, "a.ts");
        assert!(toks(&spans, code).contains(&("const".into(), Tok::Keyword)));
        assert!(toks(&spans, code).contains(&("1".into(), Tok::Number)));
        let py = "def foo():";
        let spans = highlight_line(py, "a.py");
        assert!(toks(&spans, py).contains(&("def".into(), Tok::Keyword)));
    }

    #[test]
    fn strings_comments_calls_and_params() {
        let code = "function add(a, b) { return log('x') // done";
        let t = toks(&highlight_line(code, "a.js"), code);
        assert!(t.contains(&("a".into(), Tok::Param)));
        assert!(t.contains(&("b".into(), Tok::Param)));
        assert!(t.contains(&("log".into(), Tok::Function)));
        assert!(t.contains(&("'x'".into(), Tok::String)));
        assert!(t.contains(&("// done".into(), Tok::Comment)));
        // A call site's arguments stay plain.
        let call = "foo(bar)";
        assert!(!toks(&highlight_line(call, "a.js"), call).iter().any(|(_, k)| *k == Tok::Param));
    }

    #[test]
    fn template_literal_colours_code_holes() {
        let code = "const s = `a ${name} b`";
        let t = toks(&highlight_line(code, "a.ts"), code);
        assert!(t.contains(&("`a ".into(), Tok::String)));
        assert!(t.contains(&(" b`".into(), Tok::String)));
    }

    #[test]
    fn block_comment_state_carries_across_lines() {
        let lines = [
            line("ctx", " /* start"),
            line("ctx", " middle"),
            line("ctx", " end */"),
            line("ctx", " const x = 1"),
        ];
        let lang = Lang::for_file("a.js");
        let contexts = line_contexts(&lines, &lang);
        assert!(!contexts[0].1.block_comment);
        assert!(contexts[1].1.block_comment);
        assert!(contexts[2].1.block_comment);
        assert!(!contexts[3].1.block_comment);
        let spans = highlight(" middle", contexts[1].0, contexts[1].1, &lang);
        assert_eq!(spans, vec![Span { start: 0, end: 7, tok: Tok::Comment }]);
    }

    #[test]
    fn vue_sfc_sections_are_tracked() {
        let lines = [
            line("ctx", " <template>"),
            line("ctx", " <div>hello</div>"),
            line("ctx", " </template>"),
            line("ctx", " <script setup>"),
            line("ctx", " const x = 1"),
        ];
        let contexts = line_contexts(&lines, &Lang::for_file("a.vue"));
        let sections: Vec<Section> = contexts.iter().map(|c| c.0).collect();
        assert_eq!(
            sections,
            vec![Section::Template, Section::Template, Section::Template, Section::Template, Section::Script]
        );
    }

    #[test]
    fn css_and_json_tokens() {
        let css = "  color: #fff;";
        let t = toks(&highlight_line(css, "a.css"), css);
        assert!(t.contains(&("color".into(), Tok::Support)));
        assert!(t.contains(&("#fff".into(), Tok::Number)));
        let json = r#"{"key": 1, "v": "s", "b": true}"#;
        let t = toks(&highlight_line(json, "a.json"), json);
        assert!(t.contains(&("\"key\"".into(), Tok::Support)));
        assert!(t.contains(&("\"s\"".into(), Tok::String)));
        assert!(t.contains(&("1".into(), Tok::Number)));
        assert!(t.contains(&("true".into(), Tok::Keyword)));
    }

    #[test]
    fn similar_lines_get_word_marks() {
        let lines = [line("del", "-const value = 1"), line("add", "+const value = 2")];
        let marks = mark_changed_lines(&lines, &[0], &[1]);
        assert!(!marks[&0].is_empty());
        assert!(!marks[&1].is_empty());
    }

    #[test]
    fn unrelated_lines_get_no_marks() {
        let lines = [line("del", "-Memo = dto.memo"), line("add", "+PayDate = dto.paydate,")];
        assert!(mark_changed_lines(&lines, &[0], &[1]).is_empty());
    }
}
