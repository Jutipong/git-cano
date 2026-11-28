import { defineStore } from 'pinia'
import { ref } from 'vue'

/** Icons a confirm can draw — the header tile, the confirm button and target rows share one set (mapped in ConfirmDialog.vue). */
export type ConfirmIcon =
    | 'delete'
    | 'reset'
    | 'force-push'
    | 'revert'
    | 'reflog'
    | 'push'
    | 'stash'
    | 'workspace'
    | 'key'
    | 'terminal'
    | 'kill'
    | 'close'
    | 'init'
    | 'edit'
    | 'branch'
    | 'remote'
    | 'tag'
    | 'commit'
    | 'file'
    | 'folder'

/** One row of the target card. Parts render in this order: icon, ref, → to, hash, text, path, meta. */
export interface ConfirmTargetRow {
    icon?: ConfirmIcon
    /** Ref chip — local branch (blue), remote ref (purple) or tag (yellow). */
    ref?: { name: string; kind: 'branch' | 'remote' | 'tag' }
    /** Where a ref moves or is pushed to — another ref chip or a commit hash, drawn after an arrow. */
    to?: { name: string; kind: 'branch' | 'remote' | 'tag' | 'hash' }
    hash?: string
    /** Plain label: a stash message, terminal name, commit subject. */
    text?: string
    /** Monospace path; the folder part is dimmed like the Changes panel. */
    path?: string
    /** Right-aligned hint such as "local", "untracked", "3 shells". */
    meta?: string
}

export interface ConfirmOptions {
    title?: string
    /** Subtitle under the title — what happens when confirmed. */
    message: string
    confirmLabel?: string
    cancelLabel?: string
    /** Red for destructive actions, orange for risky ones; omitted = neutral teal. */
    tone?: 'danger' | 'warn'
    /** Header tile icon for plain confirms (flow and changes dialogs pick their own). */
    icon?: ConfirmIcon
    confirmIcon?: ConfirmIcon
    /** Card naming what the action applies to, e.g. `{ label: 'Branch', rows: [{ icon: 'branch', ref: … }] }`. */
    target?: { label: string; rows: ConfirmTargetRow[] }
    /** Short consequence list — what is lost, what needs care, what is kept. */
    effects?: { kind: 'lost' | 'warn' | 'kept'; text: string }[]
    /** Footer recovery hint: "Cannot be undone" / "Undo from the toast" / "Nothing on disk changes". */
    note?: 'irreversible' | 'undoable' | 'disk-safe'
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
