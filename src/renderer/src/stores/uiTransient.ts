import { defineStore } from 'pinia'
import { ref } from 'vue'

import { useUiStore } from './ui'
export type ToastKind = 'success' | 'error' | 'warning' | 'info' | 'fetch' | 'pull' | 'push' | 'stash'

export interface ToastAction {
    label: string
    act: () => void
}

export interface NotifyOptions {
    asToast?: boolean
    /** Per-toast lifetime in ms (default TOAST_DURATION) — drives both expiry and the progress ring. */
    durationMs?: number
    /** Optional action button (e.g. Undo) rendered inside the toast. */
    action?: ToastAction
}

interface ToastMessage {
    id: number
    message: string
    type: ToastKind
    /** Full lifetime — the ring's CSS countdown runs for exactly this long and pauses with the `paused` class. */
    durationMs: number
    action: ToastAction | null
    paused: boolean
}

/**
 * One expiry timer per toast, kept outside reactive state. The ring is a CSS animation, so nothing re-renders while a toast counts down (a
 * 50 ms ticker used to rebuild the toast array 20 times a second).
 */
interface ToastClock {
    timer: ReturnType<typeof setTimeout> | null
    remainingMs: number
    startedAt: number
}

const toastClocks = new Map<number, ToastClock>()
let nextToastId = 0

export const TOAST_DURATION = 15000

function inferToastKind(message: string): ToastKind {
    const value = message.toLowerCase()

    if (/error|failed|failure|fatal|cannot|invalid|unable|denied|rejected|not found|conflict|couldn.t|can.t/.test(value)) {
        return 'error'
    }
    if (/warning|discard|abort|aborted|enter .* first|nothing to|no .* found|clean/.test(value)) {
        return 'warning'
    }
    if (
        /success|completed|created|fetched|pulled|pushed|staged|unstaged|merged|resolved|checked out|copied|refreshed|continued|reverted|cherry-picked|reset|committed|theme/.test(
            value
        )
    ) {
        return 'success'
    }
    return 'info'
}

export const useUiTransientStore = defineStore('uiTransient', () => {
    const searchQuery = ref('')
    const toasts = ref<ToastMessage[]>([])
    const errorDialog = ref<string | null>(null)
    const busy = ref<string | null>(null)
    const stashListTick = ref(0)
    /** Fullscreen shared by DiffView and FilePreviewModal, so a preview opened over a fullscreen diff opens fullscreen too. */
    const overlayFullscreen = ref(false)
    let busyCount = 0

    function bumpStashList() {
        stashListTick.value++
    }

    function startToastClock(id: number, clock: ToastClock) {
        clock.startedAt = Date.now()
        clock.timer = setTimeout(() => dismissToast(id), clock.remainingMs)
    }

    function dismissToast(id: number) {
        const clock = toastClocks.get(id)
        if (clock?.timer) clearTimeout(clock.timer)
        toastClocks.delete(id)
        toasts.value = toasts.value.filter(t => t.id !== id)
    }

    function runToastAction(id: number) {
        const found = toasts.value.find(t => t.id === id)
        if (!found?.action) return
        dismissToast(id)
        found.action.act()
    }

    /** Freeze a toast's countdown while the pointer rests on it. */
    function pauseToast(id: number) {
        const found = toasts.value.find(t => t.id === id)
        const clock = toastClocks.get(id)
        if (!found || !clock || found.paused) return
        found.paused = true
        if (clock.timer) clearTimeout(clock.timer)
        clock.timer = null
        clock.remainingMs -= Date.now() - clock.startedAt
    }

    /** Resume a paused toast with the time it had left. */
    function resumeToast(id: number) {
        const found = toasts.value.find(t => t.id === id)
        const clock = toastClocks.get(id)
        if (!found || !clock || !found.paused) return
        found.paused = false
        startToastClock(id, clock)
    }

    function notify(message: string, type?: ToastKind, opts?: NotifyOptions) {
        const kind = type ?? inferToastKind(message)
        if (kind === 'error' && !opts?.asToast) {
            errorDialog.value = message
            return
        }
        const durationMs = opts?.durationMs ?? useUiStore().toastDurationSec * 1000
        const id = ++nextToastId
        toasts.value.push({
            id,
            message,
            type: kind,
            durationMs,
            action: opts?.action ?? null,
            paused: false,
        })
        const clock: ToastClock = { timer: null, remainingMs: durationMs, startedAt: 0 }
        toastClocks.set(id, clock)
        startToastClock(id, clock)
    }

    function closeErrorDialog() {
        errorDialog.value = null
    }

    async function withBusy<T>(fn: () => Promise<T>, label = 'Working…'): Promise<T> {
        busy.value = label
        busyCount++
        try {
            return await fn()
        } finally {
            if (--busyCount === 0) busy.value = null
        }
    }

    return {
        searchQuery,
        toasts,
        errorDialog,
        busy,
        stashListTick,
        overlayFullscreen,
        bumpStashList,
        notify,
        dismissToast,
        runToastAction,
        pauseToast,
        resumeToast,
        closeErrorDialog,
        withBusy,
    }
})
