<script setup lang="ts">
    import { errorMessage } from '@shared/errors'
    import { computed, ref, useTemplateRef, watch } from 'vue'
    import ILucideArrowDown from '~icons/lucide/arrow-down'
    import ILucideArrowUp from '~icons/lucide/arrow-up'
    import ILucideGitBranch from '~icons/lucide/git-branch'

    import { useRepoStore } from '../stores/repo'
    import { useUiTransientStore } from '../stores/uiTransient'
    import { handleListKeydown } from '../utils/listKeyboard'
    import { useModalA11y } from '../utils/modalA11y'
    import { describeResultCommit, previewRebase } from '../utils/rebaseResult'
    import CloseXIcon from './CloseXIcon.vue'

    import type { CommitNode, RebaseCommand } from '@shared/types'

    interface Entry {
        command: RebaseCommand
        hash: string
        shortHash: string
        author: string
        subject: string
        message: string
    }

    const props = defineProps<{ baseRef: string }>()
    const emit = defineEmits<{ (e: 'cancel'): void; (e: 'done', message: string): void; (e: 'paused', message: string): void }>()

    // Pin the repo the plan was loaded from: the modal can outlive a tab switch, and the rebase
    // must never run against whichever repo happens to be active at Start time.
    const repoPath = useRepoStore().repo?.path

    const COMMANDS: RebaseCommand[] = ['pick', 'reword', 'squash', 'fixup', 'edit', 'drop']
    const EDITABLE_COMMANDS: RebaseCommand[] = ['reword', 'squash']

    const entries = ref<Entry[] | null>(null)
    const running = ref(false)
    const error = ref<string | null>(null)
    const dialog = useTemplateRef<HTMLElement>('dialog')

    useModalA11y({
        active: () => true,
        container: dialog,
        onClose: () => {
            if (!running.value) emit('cancel')
        },
    })

    const result = computed(() => previewRebase(entries.value ?? []))
    const canStart = computed(() => !!entries.value?.length && !running.value && !result.value.orphanFold && result.value.commits.length > 0)

    async function loadPlan() {
        try {
            const commits = await window.api.rebasePlan(props.baseRef, repoPath)
            entries.value = commits.map((commit: CommitNode) => ({
                command: 'pick' as RebaseCommand,
                hash: commit.hash,
                shortHash: commit.shortHash,
                author: commit.author,
                subject: commit.subject,
                message: commit.subject,
            }))
        } catch (error_) {
            error.value = errorMessage(error_)
        }
    }

    watch(() => props.baseRef, loadPlan, { immediate: true })

    async function start() {
        const plan = entries.value
        if (!plan || !canStart.value) return
        running.value = true
        error.value = null
        try {
            const outcome = await useUiTransientStore().withBusy(
                () =>
                    window.api.rebaseStart(
                        props.baseRef,
                        plan.map(entry => ({ command: entry.command, hash: entry.hash, message: entry.message })),
                        repoPath
                    ),
                'Rebasing…'
            )
            if (outcome.completed) emit('done', outcome.message)
            else emit('paused', outcome.message)
        } catch (error_) {
            error.value = errorMessage(error_)
        } finally {
            running.value = false
        }
    }

    function update(index: number, patch: Partial<Entry>) {
        entries.value = entries.value?.map((entry, i) => (i === index ? { ...entry, ...patch } : entry)) ?? null
    }
    function move(index: number, delta: -1 | 1) {
        const current = entries.value
        if (!current) return
        const target = index + delta
        if (target < 0 || target >= current.length) return
        const next = [...current]
        ;[next[index], next[target]] = [next[target], next[index]]
        entries.value = next
    }
</script>

<template>
    <div class="confirm-dialog-overlay">
        <div
            ref="dialog"
            class="confirm-dialog rebase-dialog"
            role="dialog"
            aria-modal="true"
            aria-labelledby="rebase-editor-title"
            tabindex="-1">
            <div class="confirm-dialog-header flow">
                <i-lucide-git-branch
                    width="17"
                    height="17"
                    aria-hidden="true" />
                <strong id="rebase-editor-title">Interactive rebase onto</strong>
                <code class="rebase-base">{{ baseRef }}</code>
                <span class="spacer" />
                <span
                    v-if="entries && entries.length"
                    class="rebase-count-chip">
                    {{ entries.length }} commits → <strong>{{ result.commits.length }}</strong>
                </span>
                <button
                    class="icon-btn danger commit-close-btn"
                    title="Close"
                    aria-label="Close"
                    tabindex="-1"
                    :disabled="running"
                    @click="emit('cancel')">
                    <CloseXIcon />
                </button>
            </div>

            <div
                v-if="error"
                class="rebase-error">
                {{ error }}
            </div>

            <div
                v-if="!entries && !error"
                class="rebase-loading">
                Loading commits…
            </div>
            <div
                v-if="entries && entries.length === 0"
                class="rebase-loading">
                No commits between HEAD and {{ baseRef }}
            </div>

            <div
                v-if="entries && entries.length > 0"
                class="rebase-panes">
                <div class="rebase-plan">
                    <span class="rebase-pane-label">Plan</span>
                    <div
                        class="rebase-list"
                        tabindex="0"
                        role="listbox"
                        aria-label="Rebase plan"
                        @keydown="event => handleListKeydown(event, '.rebase-plan-row')">
                        <div
                            v-for="(entry, index) in entries"
                            :key="entry.hash"
                            class="rebase-plan-row"
                            :class="{ dropped: entry.command === 'drop' }"
                            :data-index="index"
                            tabindex="-1"
                            role="option">
                            <select
                                v-model="entry.command"
                                class="rebase-command"
                                :class="`c-${entry.command}`"
                                :aria-label="`Command for ${entry.shortHash}`"
                                tabindex="-1"
                                :disabled="running">
                                <option
                                    v-for="command in COMMANDS"
                                    :key="command"
                                    :value="command">
                                    {{ command }}
                                </option>
                            </select>
                            <input
                                v-if="EDITABLE_COMMANDS.includes(entry.command)"
                                v-model="entry.message"
                                class="rebase-message"
                                :placeholder="entry.subject"
                                :aria-label="`Message for ${entry.shortHash}`"
                                :disabled="running" />
                            <span
                                v-else
                                class="rebase-subject"
                                :title="entry.subject"
                                >{{ entry.subject }}</span
                            >
                            <code class="rebase-hash">{{ entry.shortHash }}</code>
                            <span class="rebase-row-actions">
                                <button
                                    class="icon-btn"
                                    title="Move up"
                                    aria-label="Move up"
                                    tabindex="-1"
                                    :disabled="running || index === 0"
                                    @click="move(index, -1)">
                                    <i-lucide-arrow-up
                                        width="12"
                                        height="12" />
                                </button>
                                <button
                                    class="icon-btn"
                                    title="Move down"
                                    aria-label="Move down"
                                    tabindex="-1"
                                    :disabled="running || index === entries.length - 1"
                                    @click="move(index, 1)">
                                    <i-lucide-arrow-down
                                        width="12"
                                        height="12" />
                                </button>
                            </span>
                        </div>
                    </div>
                </div>
                <div class="rebase-result">
                    <span class="rebase-pane-label">Result</span>
                    <ol class="rebase-result-list">
                        <li
                            v-for="commit in result.commits"
                            :key="commit.key"
                            class="rebase-result-row"
                            :class="{ folded: commit.count > 1, pauses: commit.pauses }">
                            <span class="rebase-result-dot" />
                            <span class="rebase-result-text">
                                <strong :title="commit.subject">{{ commit.subject }}</strong>
                                <span>{{ describeResultCommit(commit) }}</span>
                            </span>
                        </li>
                        <li class="rebase-result-row base">
                            <span class="rebase-result-dot" />
                            <span class="rebase-result-text">
                                <strong>{{ baseRef }}</strong>
                                <span>base</span>
                            </span>
                        </li>
                    </ol>
                </div>
            </div>

            <div class="confirm-dialog-actions rebase-actions">
                <span
                    class="rebase-hint"
                    :class="{ warn: result.orphanFold }">
                    {{
                        result.orphanFold
                            ? 'squash / fixup needs a kept commit above it'
                            : 'edit pauses to amend · conflicts pause the rebase in the Changes panel'
                    }}
                </span>
                <button
                    class="btn"
                    :disabled="running"
                    @click="emit('cancel')">
                    Cancel
                </button>
                <button
                    class="btn primary"
                    :disabled="!canStart"
                    @click="start()">
                    {{ running ? 'Rebasing…' : 'Start rebase' }}
                </button>
            </div>
        </div>
    </div>
</template>

<style scoped></style>
