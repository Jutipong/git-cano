import { useRepoStore } from '../stores/repo'
import { switchDialog } from './switch'

import type { LocalChangesMode } from '@shared/types'

/**
 * Returns the local-changes mode for checking out `branch`, or null if cancelled. A clean working tree switches without asking —
 * 'stash'/'discard' would be no-ops anyway.
 *
 * The cached store status short-circuits the dirty case: the dialog opens instantly instead of waiting for another `git status`
 * (main re-checks before stashing, so a stale-dirty cache can only show an unnecessary dialog). A cached-clean tree is verified
 * with one status spawn so edits made after the last refresh can't silently skip the dialog.
 */
export async function resolveCheckoutMode(branch: string): Promise<LocalChangesMode | null> {
    if (useRepoStore().repo?.files.length) return switchDialog(branch)
    const status = await window.api.status().catch(() => null)
    if (!status || status.files.length === 0) return 'keep'
    return switchDialog(branch)
}

/** Warning shown when a branch switch/create left the stash entry behind because it could not be reapplied cleanly. */
export const STASH_KEPT_MESSAGE = 'Local changes could not be reapplied cleanly — the stash entry is still saved'

/** True when a branch switch/create could not reapply its stash cleanly — that stash entry is still in the stash list. */
export function stashWasKept(result: unknown): boolean {
    return !!result && typeof result === 'object' && (result as { stashKept?: unknown }).stashKept === true
}
