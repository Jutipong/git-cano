/**
 * Clipboard-key gating for the terminal panel. Ctrl+C inside a shell is the interrupt character (ETX / 0x03), so xterm must keep every plain
 * Ctrl+C — copy is layered on top the way Windows Terminal does it: the explicit Ctrl+Shift+C always copies, and on Windows/Linux a plain
 * Ctrl+C copies only while text is selected (interrupting needs no selection). macOS keeps Cmd+C for copy and never steals Ctrl+C from the
 * shell.
 *
 * Paste follows Windows Terminal too: xterm turns Ctrl+V into a literal `^V` for the shell (cmd echoes it, PSReadLine does not paste the
 * clipboard either), so Ctrl+V and Ctrl+Shift+V paste on Windows/Linux. macOS needs nothing — Cmd+V is the browser's own paste.
 * An image-only clipboard has no text to paste, so `TerminalView` forwards the key to the PTY and lets a TUI (opencode, Claude Code)
 * read the screenshot from the OS clipboard itself.
 */

import { mainKeysOf } from './shortcuts'

export type TerminalCopyAction = 'pass' | 'copy' | 'consume' | 'paste'

type ClipboardKeyEvent = Pick<KeyboardEvent, 'type' | 'key' | 'code' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'altKey'>

function pasteDecision(event: ClipboardKeyEvent, mac: boolean): TerminalCopyAction {
    if (mac) return 'pass'
    // `altKey` also excludes AltGr, which Windows reports as Ctrl+Alt.
    if (event.ctrlKey && !event.altKey && !event.metaKey) return 'paste'
    return 'pass'
}

export function terminalCopyDecision(event: ClipboardKeyEvent, hasSelection: boolean, mac: boolean): TerminalCopyAction {
    // xterm fires the custom handler for keydown and keypress — act once, on keydown.
    if (event.type !== 'keydown') return 'pass'
    // The physical key counts too, so a Thai/Cyrillic layout keeps Ctrl+Shift+C / Ctrl+V working.
    const keys = mainKeysOf(event).map(key => key.toLowerCase())
    if (keys.includes('v')) return pasteDecision(event, mac)
    if (!keys.includes('c')) return 'pass'
    // Ctrl+Shift+C is the terminal-wide copy combo (Windows Terminal, Linux terminals). Consume it
    // even with nothing selected so it can never reach the shell or open DevTools.
    if (event.ctrlKey && event.shiftKey && !event.altKey && !event.metaKey) return hasSelection ? 'copy' : 'consume'
    if (event.altKey) return 'pass'
    if (mac) {
        // macOS copies with Cmd+C; Ctrl+C stays the shell's interrupt.
        if (event.metaKey && !event.shiftKey) return hasSelection ? 'copy' : 'consume'
        return 'pass'
    }
    // Windows/Linux: a selection turns plain Ctrl+C into copy, otherwise it stays ETX for the shell.
    if (event.ctrlKey && !event.shiftKey && !event.metaKey) return hasSelection ? 'copy' : 'pass'
    return 'pass'
}
