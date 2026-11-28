<script setup lang="ts">
    import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
    import ArrowDown from '~icons/lucide/arrow-down'
    import ArrowUp from '~icons/lucide/arrow-up'
    import Copy from '~icons/lucide/copy'
    import Crosshair from '~icons/lucide/crosshair'
    import GitBranch from '~icons/lucide/git-branch'
    import GitBranchPlus from '~icons/lucide/git-branch-plus'
    import GitCommitVertical from '~icons/lucide/git-commit-vertical'
    import GitMerge from '~icons/lucide/git-merge'
    import ListRestart from '~icons/lucide/list-restart'
    import Tag from '~icons/lucide/tag'
    import Trash2 from '~icons/lucide/trash2'
    import Zap from '~icons/lucide/zap'

    import { useMenuKeyboard } from '../utils/menuKeyboard'
    import MenuHeader from './MenuHeader.vue'

    export interface LocalBranchMenuState {
        x: number
        y: number
        branch: { name: string; current: boolean; detached?: boolean; commitHash?: string; ahead?: number; behind?: number }
        hasRemote: boolean
        currentBranch?: string
        soloed?: boolean
        /** Any solo active — deletes are locked until unsolo */
        soloActive?: boolean
    }

    const props = defineProps<{ menu: LocalBranchMenuState | null }>()
    const emit = defineEmits<{
        (e: 'close'): void
        (e: 'push', branch: LocalBranchMenuState['branch']): void
        (e: 'pull', branch: LocalBranchMenuState['branch']): void
        (e: 'pullRebase', branch: LocalBranchMenuState['branch']): void
        (e: 'forcePush', branch: LocalBranchMenuState['branch']): void
        (e: 'rebaseOnto', branch: LocalBranchMenuState['branch']): void
        (e: 'mergeInto', branch: LocalBranchMenuState['branch']): void
        (e: 'delete', branch: LocalBranchMenuState['branch']): void
        (e: 'createBranchHere', branch: LocalBranchMenuState['branch']): void
        (e: 'createTagHere', branch: LocalBranchMenuState['branch']): void
        (e: 'solo', branch: LocalBranchMenuState['branch']): void
        (e: 'copyName', branch: LocalBranchMenuState['branch']): void
    }>()
    const root = ref<HTMLElement | null>(null)

    useMenuKeyboard({
        active: () => !!props.menu,
        container: root,
        onClose: () => emit('close'),
    })

    function onDocMouseDown(event: MouseEvent) {
        if (props.menu && root.value && !root.value.contains(event.target as Node)) emit('close')
    }

    onMounted(() => document.addEventListener('mousedown', onDocMouseDown))
    onBeforeUnmount(() => document.removeEventListener('mousedown', onDocMouseDown))

    function act(
        kind:
            | 'push'
            | 'pull'
            | 'pullRebase'
            | 'forcePush'
            | 'rebaseOnto'
            | 'mergeInto'
            | 'delete'
            | 'createBranchHere'
            | 'createTagHere'
            | 'copyName'
            | 'solo'
    ) {
        const branch = props.menu?.branch
        if (!branch) return
        emit('close')
        if (kind === 'push') emit('push', branch)
        else if (kind === 'pull') emit('pull', branch)
        else if (kind === 'pullRebase') emit('pullRebase', branch)
        else if (kind === 'forcePush') emit('forcePush', branch)
        else if (kind === 'rebaseOnto') emit('rebaseOnto', branch)
        else if (kind === 'mergeInto') emit('mergeInto', branch)
        else if (kind === 'delete') emit('delete', branch)
        else if (kind === 'createBranchHere') emit('createBranchHere', branch)
        else if (kind === 'createTagHere') emit('createTagHere', branch)
        else if (kind === 'solo') emit('solo', branch)
        else emit('copyName', branch)
    }

    /** Header subtitle: where the branch stands against its upstream. */
    const branchSummary = computed(() => {
        const branch = props.menu?.branch
        if (!branch) return ''
        const parts: string[] = []
        if (branch.current) parts.push('Current branch')
        if (branch.ahead) parts.push(`↑${branch.ahead} ahead`)
        if (branch.behind) parts.push(`↓${branch.behind} behind`)
        if (!props.menu?.hasRemote) parts.push('No remote')
        return parts.join(' · ')
    })

    function menuStyle() {
        if (!props.menu) return {}
        // Header + section labels ≈ 150px, ~11 rows of 30px.
        return {
            left: `${Math.min(props.menu.x, window.innerWidth - 350)}px`,
            top: `${Math.max(8, Math.min(props.menu.y, window.innerHeight - 480))}px`,
        }
    }
</script>

<template>
    <!-- Teleported: the sidebar clips its subtree in mini mode (clip-path reveal), which
         else cuts the fixed menu off at the sidebar's right edge. -->
    <Teleport to="body">
        <div
            v-if="menu"
            ref="root"
            class="local-branch-menu ctx-menu"
            role="menu"
            :style="menuStyle()">
            <MenuHeader
                tone="green"
                :title="menu.branch.name"
                :subtitle="branchSummary">
                <GitBranch
                    width="15"
                    height="15" />
            </MenuHeader>
            <div class="ctx-label">Sync</div>
            <button
                class="local-branch-menu-item ctx-item green"
                :disabled="!menu.hasRemote || menu.branch.detached"
                @click="act('push')">
                <ArrowUp
                    class="ctx-ic"
                    width="14"
                    height="14" />
                <span class="ctx-text">Push</span>
                <span
                    v-if="menu.branch.ahead"
                    class="ctx-hint"
                    aria-hidden="true">
                    ↑{{ menu.branch.ahead }}
                </span>
            </button>
            <button
                class="local-branch-menu-item ctx-item blue"
                :disabled="!menu.hasRemote || menu.branch.detached"
                @click="act('pull')">
                <ArrowDown
                    class="ctx-ic"
                    width="14"
                    height="14" />
                <span class="ctx-text">Pull</span>
                <span
                    v-if="menu.branch.behind"
                    class="ctx-hint"
                    aria-hidden="true">
                    ↓{{ menu.branch.behind }}
                </span>
            </button>
            <button
                v-if="menu.branch.current"
                class="local-branch-menu-item ctx-item orange"
                :disabled="!menu.hasRemote || menu.branch.detached"
                @click="act('pullRebase')">
                <GitCommitVertical
                    class="ctx-ic"
                    width="14"
                    height="14" />
                <span class="ctx-text">Pull (rebase)</span>
            </button>
            <template v-if="!menu.branch.current">
                <div class="ctx-sep" />
                <div class="ctx-label">Integrate</div>
                <button
                    v-if="menu.currentBranch && menu.currentBranch !== 'HEAD (detached)'"
                    class="local-branch-menu-item ctx-item accent"
                    :disabled="menu.branch.detached"
                    @click="act('mergeInto')">
                    <GitMerge
                        class="ctx-ic"
                        width="14"
                        height="14" />
                    <span class="ctx-text">Merge {{ menu.branch.name }} into {{ menu.currentBranch }}</span>
                </button>
                <button
                    class="local-branch-menu-item ctx-item accent"
                    :disabled="menu.branch.detached"
                    @click="act('rebaseOnto')">
                    <ListRestart
                        class="ctx-ic"
                        width="14"
                        height="14" />
                    <span class="ctx-text">Rebase {{ menu.currentBranch || 'current branch' }} onto this</span>
                </button>
            </template>
            <div class="ctx-sep" />
            <div class="ctx-label">Branch</div>
            <button
                class="local-branch-menu-item ctx-item green"
                @click="act('createBranchHere')">
                <GitBranchPlus
                    class="ctx-ic"
                    width="14"
                    height="14" />
                <span class="ctx-text">Create branch from here…</span>
            </button>
            <button
                class="local-branch-menu-item ctx-item orange"
                @click="act('createTagHere')">
                <Tag
                    class="ctx-ic"
                    width="14"
                    height="14" />
                <span class="ctx-text">Create tag here…</span>
            </button>
            <button
                class="local-branch-menu-item ctx-item accent"
                :disabled="menu.branch.detached"
                @click="act('solo')">
                <Crosshair
                    class="ctx-ic"
                    width="14"
                    height="14" />
                <span class="ctx-text">{{ menu.soloed ? 'Unsolo' : 'Solo' }}</span>
                <span
                    class="ctx-hint"
                    aria-hidden="true">
                    view only
                </span>
            </button>
            <div class="ctx-danger">
                <div class="ctx-label">Danger</div>
                <button
                    class="local-branch-menu-item ctx-item danger has-desc"
                    :disabled="!menu.hasRemote || menu.branch.detached"
                    @click="act('forcePush')">
                    <Zap
                        class="ctx-ic"
                        width="14"
                        height="14" />
                    <span class="ctx-text">
                        Force push
                        <span class="ctx-desc">Overwrite the remote branch</span>
                    </span>
                </button>
                <button
                    class="local-branch-menu-item ctx-item danger"
                    :disabled="menu.branch.current || menu.branch.detached || menu.soloActive"
                    :title="menu.soloActive ? 'Unsolo before deleting' : ''"
                    @click="act('delete')">
                    <Trash2
                        class="ctx-ic"
                        width="14"
                        height="14" />
                    <span class="ctx-text">Delete branch</span>
                </button>
            </div>
            <div class="ctx-sep" />
            <button
                class="local-branch-menu-item ctx-item"
                @click="act('copyName')">
                <Copy
                    class="ctx-ic"
                    width="14"
                    height="14" />
                <span class="ctx-text">Copy branch name</span>
            </button>
        </div>
    </Teleport>
</template>
