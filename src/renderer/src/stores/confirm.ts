import { defineStore } from 'pinia'
import { ref } from 'vue'
export interface ConfirmOptions {
    title?: string
    message: string
    confirmLabel?: string
    danger?: boolean
    confirmIcon?: 'reset' | 'delete' | 'force-push'
    /**
     * Merge-style dialog (branch merge, cherry-pick): the header reads "<verb> <from> into <to>", the message becomes its subtitle, and the
     * body shows a From/Into card with a small lane diagram. `label: 'cherry-pick'` switches the verb and the row names.
     */
    flow?: {
        from: string
        to: string
        label?: string
        /** Commits the merge brings in — shown next to the source when known. */
        commits?: number
        /** State of the target, e.g. "current branch" / "not checked out". */
        toNote?: string
        fastForward?: boolean
    }
    /** Pre-computed check result shown as a status row (✓ ok / ⚠ warn / dim unknown); `detail` adds a second line in flow dialogs. */
    status?: { kind: 'ok' | 'warn' | 'unknown'; text: string; detail?: string }
    /** Files the dry run says will conflict — listed under the status in flow dialogs. */
    conflicts?: string[]
    /**
     * Working-tree files blocking the action — renders the merge-style layout with a "Changed files" list. `badge` is the Changes
     * panel's status letter (M / A / D / U).
     */
    changes?: { path: string; badge: string }[]
    /** Small hint at the left of the action row (flow and changes dialogs). */
    footnote?: string
    /** Optional checkbox above the actions — only honored by confirmDialogWithOption(). */
    checkOption?: { label: string; defaultChecked?: boolean }
}

export interface ConfirmResult {
    ok: boolean
    checked: boolean
}

export interface ConfirmRequest extends ConfirmOptions {
    resolve: (result: ConfirmResult) => void
    checked: boolean
}

export const useConfirmStore = defineStore('confirm', () => {
    const current = ref<ConfirmRequest | null>(null)

    function open(options: ConfirmOptions, resolve: (result: ConfirmResult) => void) {
        current.value = { ...options, checked: options.checkOption?.defaultChecked ?? false, resolve }
    }

    function request(options: ConfirmOptions): Promise<boolean> {
        return new Promise(resolve => {
            open(options, result => resolve(result.ok))
        })
    }

    function requestWithOption(options: ConfirmOptions): Promise<ConfirmResult> {
        return new Promise(resolve => {
            open(options, resolve)
        })
    }

    function settle(ok: boolean): void {
        const request = current.value
        current.value = null
        request?.resolve({ ok, checked: request.checked })
    }

    return { current, request, requestWithOption, settle }
})
