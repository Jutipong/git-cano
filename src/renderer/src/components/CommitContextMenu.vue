<script setup lang="ts">
    import { inject, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
    import Cherry from '~icons/lucide/cherry'
    import ChevronRight from '~icons/lucide/chevron-right'
    import CircleCheck from '~icons/lucide/circle-check'
    import Combine from '~icons/lucide/combine'
    import Copy from '~icons/lucide/copy'
    import CornerDownRight from '~icons/lucide/corner-down-right'
    import GitBranch from '~icons/lucide/git-branch'
    import GitBranchPlus from '~icons/lucide/git-branch-plus'
    import GitCommitVertical from '~icons/lucide/git-commit-vertical'
    import Globe2 from '~icons/lucide/globe2'
    import RotateCcw from '~icons/lucide/rotate-ccw'
    import Tag from '~icons/lucide/tag'
    import Trash2 from '~icons/lucide/trash2'
    import Undo2 from '~icons/lucide/undo-2'

    import { useMenuKeyboard } from '../utils/menuKeyboard'
    import MenuHeader from './MenuHeader.vue'

    import type { NotifyOptions, ToastKind } from '../stores/uiTransient'
    import type { CommitNode } from '@shared/types'

    /** A branch pointing at the menu's commit — listed as its own `Checkout <branch>` item. */
    export interface CommitBranchOption {
        kind: 'local' | 'remote'
        /** Local branch name shown in the menu and checked out for both kinds. */
        name: string
        /** Full remote ref (`origin/dev`) — only for remote targets. */
        remoteRef?: string
    }

    export interface CommitMenuState {
        x: number
        y: number
        commit: CommitNode
        squashCount?: number
        /** Branches at the commit, local first; remote-only entries create/track the local branch. */
        checkoutBranches?: CommitBranchOption[]
    }

    const props = defineProps<{ menu: CommitMenuState | null }>()
    const emit = defineEmits<{
        (e: 'close'): void
        (e: 'checkout', commit: CommitNode): void
        (e: 'checkout-branch', branch: CommitBranchOption): void
        (e: 'create-branch', commit: CommitNode): void
        (e: 'create-tag', commit: CommitNode): void
        (e: 'cherry-pick', commit: CommitNode): void
        (e: 'squash', commit: CommitNode): void
        (e: 'revert', commit: CommitNode): void
        (e: 'reset-soft', commit: CommitNode): void
        (e: 'reset-hard', commit: CommitNode): void
    }>()

    const notify = inject<(m: string, t?: ToastKind, o?: NotifyOptions) => void>('notify', () => {})
    const root = ref<HTMLElement | null>(null)
    const submenuOpen = ref(false)

    function close() {
        submenuOpen.value = false
        emit('close')
    }

    function focusSubmenuTrigger() {
        void nextTick(() => root.value?.querySelector<HTMLElement>('.commit-menu-wrap > .has-sub')?.focus())
    }

    function focusSubmenuFirst() {
        void nextTick(() => root.value?.querySelector<HTMLElement>('.commit-menu-sub button')?.focus())
    }

    useMenuKeyboard({
        active: () => !!props.menu,
        container: root,
        onClose: close,
        onEscape: () => {
            if (!submenuOpen.value) return false
            submenuOpen.value = false
            focusSubmenuTrigger()
            return true
        },
        onArrowRight: item => {
            if (!item.classList.contains('has-sub')) return false
            submenuOpen.value = true
            focusSubmenuFirst()
            return true
        },
        onArrowLeft: () => {
            if (!submenuOpen.value) return false
            submenuOpen.value = false
            focusSubmenuTrigger()
            return true
        },
    })

    watch(
        () => props.menu,
        current => {
            if (!current) submenuOpen.value = false
        }
    )

    function onDocMouseDown(event: MouseEvent) {
        if (props.menu && root.value && !root.value.contains(event.target as Node)) emit('close')
    }

    onMounted(() => document.addEventListener('mousedown', onDocMouseDown))
    onBeforeUnmount(() => document.removeEventListener('mousedown', onDocMouseDown))

    type CommitAction = 'create-branch' | 'create-tag' | 'cherry-pick' | 'squash' | 'revert' | 'reset-soft' | 'reset-hard'

    function act(kind: CommitAction) {
        const commit = props.menu?.commit
        if (!commit) return
        emit('close')
        if (kind === 'create-branch') emit('create-branch', commit)
        else if (kind === 'create-tag') emit('create-tag', commit)
        else if (kind === 'cherry-pick') emit('cherry-pick', commit)
        else if (kind === 'squash') emit('squash', commit)
        else if (kind === 'revert') emit('revert', commit)
        else if (kind === 'reset-soft') emit('reset-soft', commit)
        else emit('reset-hard', commit)
    }

    /** The raw-commit checkout item keeps detached-HEAD inspection available when the menu also lists branches. */
    function checkoutCommitItem() {
        const commit = props.menu?.commit
        if (!commit) return
        emit('close')
        emit('checkout', commit)
    }

    function checkoutBranch(branch: CommitBranchOption) {
        emit('close')
        emit('checkout-branch', branch)
    }

    function copyHash() {
        const commit = props.menu?.commit
        if (!commit) return
        emit('close')
        navigator.clipboard
            .writeText(commit.hash)
            .then(() => notify('Hash copied', 'success'))
            .catch(() => notify('Copy failed', 'error'))
    }

    function menuStyle() {
        if (!props.menu) return {}
        // Header + section labels ≈ 140px, rows 30px each. Branch rows grow the menu — keep the top
        // clamp in step so it never opens past the bottom edge.
        const rows = 8 + (props.menu.checkoutBranches?.length ?? 0) + ((props.menu.squashCount ?? 0) >= 2 ? 1 : 0)
        const height = 140 + rows * 30
        return {
            left: `${Math.min(props.menu.x, window.innerWidth - 350)}px`,
            top: `${Math.max(8, Math.min(props.menu.y, window.innerHeight - height))}px`,
        }
    }
</script>

<template>
    <div
        v-if="menu"
        ref="root"
        class="commit-menu ctx-menu"
        role="menu"
        :style="menuStyle()">
        <MenuHeader
            tone="pink"
            mono
            :title="menu.commit.shortHash"
            :subtitle="menu.commit.subject">
            <GitCommitVertical
                width="15"
                height="15" />
        </MenuHeader>
        <div class="ctx-label">Checkout</div>
        <button
            v-for="branch in menu.checkoutBranches ?? []"
            :key="`${branch.kind}:${branch.name}`"
            class="commit-menu-item ctx-item green"
            :title="branch.kind === 'remote' ? `Track ${branch.remoteRef}` : ''"
            @click="checkoutBranch(branch)">
            <GitBranch
                v-if="branch.kind === 'local'"
                class="ctx-ic"
                width="14"
                height="14" />
            <Globe2
                v-else
                class="ctx-ic"
                width="14"
                height="14" />
            <span class="ctx-text">
                Checkout {{ branch.name }}<template v-if="branch.kind === 'remote'"> (track {{ branch.remoteRef }})</template>
            </span>
        </button>
        <button
            class="commit-menu-item ctx-item green"
            @click="checkoutCommitItem">
            <CornerDownRight
                class="ctx-ic"
                width="14"
                height="14" />
            <span class="ctx-text">Checkout {{ menu.commit.shortHash }}</span>
            <span
                class="ctx-hint"
                aria-hidden="true">
                detached
            </span>
        </button>
        <div class="ctx-sep" />
        <div class="ctx-label">Create</div>
        <button
            class="commit-menu-item ctx-item green"
            @click="act('create-branch')">
            <GitBranchPlus
                class="ctx-ic"
                width="14"
                height="14" />
            <span class="ctx-text">Create branch here…</span>
        </button>
        <button
            class="commit-menu-item ctx-item orange"
            @click="act('create-tag')">
            <Tag
                class="ctx-ic"
                width="14"
                height="14" />
            <span class="ctx-text">Create tag here…</span>
        </button>
        <div class="ctx-sep" />
        <div class="ctx-label">Apply</div>
        <button
            class="commit-menu-item ctx-item pink"
            @click="act('cherry-pick')">
            <Cherry
                class="ctx-ic"
                width="14"
                height="14" />
            <span class="ctx-text">Cherry-pick onto HEAD</span>
        </button>
        <button
            v-if="(menu.squashCount ?? 0) >= 2"
            class="commit-menu-item ctx-item blue"
            @click="act('squash')">
            <Combine
                class="ctx-ic"
                width="14"
                height="14" />
            <span class="ctx-text">Squash {{ menu.squashCount }} commits…</span>
        </button>
        <button
            class="commit-menu-item ctx-item"
            @click="act('revert')">
            <Undo2
                class="ctx-ic"
                width="14"
                height="14" />
            <span class="ctx-text">Revert this commit</span>
            <span
                class="ctx-hint"
                aria-hidden="true">
                new commit
            </span>
        </button>
        <div class="ctx-danger">
            <div class="ctx-label">Danger</div>
            <div
                class="commit-menu-wrap ctx-wrap"
                :class="{ 'keyboard-open': submenuOpen }">
                <button
                    class="commit-menu-item ctx-item orange has-sub"
                    aria-haspopup="menu"
                    :aria-expanded="submenuOpen">
                    <RotateCcw
                        class="ctx-ic"
                        width="14"
                        height="14" />
                    <span class="ctx-text">Reset current branch to here</span>
                    <ChevronRight
                        class="ctx-chev"
                        width="13"
                        height="13" />
                </button>
                <div
                    class="commit-menu-sub ctx-sub"
                    role="menu"
                    aria-label="Reset options">
                    <button
                        class="commit-menu-item ctx-item orange has-desc"
                        @click="act('reset-soft')">
                        <CircleCheck
                            class="ctx-ic"
                            width="14"
                            height="14" />
                        <span class="ctx-text">
                            Soft
                            <span class="ctx-desc">Move the branch, keep all changes</span>
                        </span>
                    </button>
                    <button
                        class="commit-menu-item ctx-item danger has-desc"
                        @click="act('reset-hard')">
                        <Trash2
                            class="ctx-ic"
                            width="14"
                            height="14" />
                        <span class="ctx-text">
                            Hard
                            <span class="ctx-desc">Move the branch, discard all changes</span>
                        </span>
                    </button>
                </div>
            </div>
        </div>
        <div class="ctx-sep" />
        <button
            class="commit-menu-item ctx-item"
            @click="copyHash">
            <Copy
                class="ctx-ic"
                width="14"
                height="14" />
            <span class="ctx-text">Copy hash</span>
            <span
                class="ctx-hint mono"
                aria-hidden="true">
                {{ menu.commit.shortHash }}
            </span>
        </button>
    </div>
</template>
