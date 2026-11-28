import { useConfirmStore, type ConfirmOptions, type ConfirmResult } from '../stores/confirm'

export function confirmDialog(options: ConfirmOptions): Promise<boolean> {
    return useConfirmStore().request(options)
}

export function confirmDialogWithOption(options: ConfirmOptions): Promise<ConfirmResult> {
    return useConfirmStore().requestWithOption(options)
}

/** Force push asks the same thing from the sidebar branch menu and from the sync push button. */
export function forcePushConfirm(branch: string): ConfirmOptions {
    return {
        title: `Force push ${branch}`,
        message: 'The remote branch is replaced with your local history.',
        target: { label: 'Push', rows: [{ icon: 'branch', ref: { name: branch, kind: 'branch' }, meta: 'local → remote' }] },
        effects: [
            { kind: 'warn', text: 'Commits only on the remote are overwritten' },
            { kind: 'warn', text: 'Anyone who already pulled it has to reset' },
        ],
        note: 'irreversible',
        confirmLabel: 'Force push',
        tone: 'warn',
        icon: 'force-push',
        confirmIcon: 'force-push',
    }
}
