<script setup lang="ts">
    import { errorMessage } from '@shared/errors'
    import { computed, onMounted, ref, useTemplateRef } from 'vue'
    import ILucideArrowRight from '~icons/lucide/arrow-right'
    import ILucideCheck from '~icons/lucide/check'
    import ILucideCombine from '~icons/lucide/combine'
    import ILucideTriangleAlert from '~icons/lucide/triangle-alert'

    import { useRepoStore } from '../stores/repo'
    import { useUiTransientStore } from '../stores/uiTransient'
    import { useModalA11y } from '../utils/modalA11y'
    import { notifyUndoable } from '../utils/undo'
    import CloseXIcon from './CloseXIcon.vue'
    import ThinkSpinner from './ThinkSpinner.vue'

    import type { CommitNode, SquashPlan } from '@shared/types'

    const props = defineProps<{ commit: CommitNode }>()
    const emit = defineEmits<{ (e: 'close'): void; (e: 'complete', message: string): void }>()
    const repoStore = useRepoStore()
    const dialog = useTemplateRef<HTMLElement>('dialog')

    useModalA11y({
        active: () => true,
        container: dialog,
        onClose: () => emit('close'),
    })

    const plan = ref<SquashPlan | null>(null)
    const message = ref('')
    const error = ref('')
    const loading = ref(true)
    const busy = ref(false)

    const title = computed(() => message.value.split('\n')[0] ?? '')
    const titleLen = computed(() => title.value.length)
    /** Newest first, like the graph — the last row is the oldest commit whose message is kept. */
    const newestFirst = computed(() => (plan.value ? [...plan.value.commits].reverse() : []))
    const statsText = computed(() => {
        const stats = plan.value?.stats
        if (!stats) return ''
        return `${stats.files} ${stats.files === 1 ? 'file' : 'files'} · +${stats.additions} −${stats.deletions}`
    })

    onMounted(async () => {
        try {
            plan.value = await window.api.squashPlan(props.commit.hash)
            message.value = plan.value.defaultMessage
        } catch (err) {
            error.value = errorMessage(err)
        } finally {
            loading.value = false
        }
    })
    async function submit() {
        if (!plan.value || busy.value || !message.value.trim() || plan.value.dirty) return
        busy.value = true
        error.value = ''
        try {
            await useUiTransientStore().withBusy(() => window.api.squashCommits(plan.value!.base, message.value), 'Squashing…')
            await repoStore.refresh()
            await notifyUndoable(repoStore.repo?.path, `Squashed ${plan.value.commits.length} commits`)
            emit('complete', `Squashed ${plan.value.commits.length} commits`)
        } catch (err) {
            error.value = errorMessage(err)
        } finally {
            busy.value = false
        }
    }
</script>

<template>
    <div class="confirm-dialog-overlay">
        <div
            ref="dialog"
            class="confirm-dialog squash-dialog"
            role="dialog"
            aria-modal="true"
            aria-labelledby="squash-modal-title"
            tabindex="-1">
            <div class="confirm-dialog-header flow prompt-header">
                <div class="prompt-title-row">
                    <i-lucide-combine
                        class="squash-title-icon"
                        width="17"
                        height="17"
                        aria-hidden="true" />
                    <strong id="squash-modal-title">Squash {{ plan ? `${plan.commits.length} commits into 1` : 'commits' }}</strong>
                    <span class="spacer" />
                    <button
                        class="icon-btn danger commit-close-btn"
                        title="Close"
                        aria-label="Close"
                        tabindex="-1"
                        @click="emit('close')">
                        <CloseXIcon />
                    </button>
                </div>
                <div
                    v-if="plan"
                    class="prompt-from">
                    <span class="prompt-from-label">Onto</span>
                    <span class="prompt-from-dot" />
                    <code class="rebase-base">{{ repoStore.repo?.branch ?? 'HEAD' }}</code>
                    <span class="prompt-from-detail">{{ plan.base.slice(0, 7) }} · every commit in between is included</span>
                </div>
            </div>
            <div
                v-if="loading"
                class="rebase-loading">
                Loading commits…
            </div>
            <div
                v-else-if="!plan"
                class="rebase-error">
                {{ error || 'Could not load squash plan' }}
            </div>
            <template v-else>
                <div class="squash-compare">
                    <div class="squash-card">
                        <span class="squash-card-label">Before · {{ plan.commits.length }}</span>
                        <div class="squash-before-list">
                            <div
                                v-for="c in newestFirst"
                                :key="c.hash"
                                class="squash-row">
                                <span class="squash-dot" />
                                <span
                                    class="squash-subject"
                                    :title="c.subject"
                                    >{{ c.subject }}</span
                                >
                                <code class="rebase-hash">{{ c.shortHash }}</code>
                            </div>
                        </div>
                    </div>
                    <span class="squash-arrow">
                        <i-lucide-arrow-right
                            width="14"
                            height="14"
                            aria-hidden="true" />
                    </span>
                    <div class="squash-card after">
                        <span class="squash-card-label">After · 1</span>
                        <div class="squash-row after">
                            <span class="squash-dot" />
                            <span class="squash-after-text">
                                <strong>{{ title || 'Squashed commit' }}</strong>
                                <span>{{ statsText }}</span>
                            </span>
                        </div>
                    </div>
                </div>
                <div class="confirm-dialog-body prompt-body squash-body">
                    <div class="prompt-field">
                        <label
                            class="squash-label"
                            for="squash-message">
                            Commit message
                            <span
                                class="squash-count"
                                :class="{ warn: titleLen > 50, over: titleLen > 72 }"
                                >{{ titleLen }} / 72</span
                            >
                        </label>
                        <textarea
                            id="squash-message"
                            v-model="message"
                            class="squash-message"
                            rows="3"
                            placeholder="Squashed commit message"
                            :disabled="busy"
                            @input="error = ''" />
                        <span
                            v-if="error"
                            class="prompt-hint error">
                            {{ error }}
                        </span>
                        <span
                            v-else-if="plan.dirty"
                            class="prompt-hint squash-warn">
                            <i-lucide-triangle-alert
                                width="12"
                                height="12" />
                            Commit or stash your changes first — the worktree must be clean to squash
                        </span>
                        <span
                            v-else
                            class="prompt-hint ok">
                            <i-lucide-check
                                width="12"
                                height="12" />
                            Message starts from the oldest commit · worktree clean
                        </span>
                    </div>
                </div>
            </template>
            <div class="confirm-dialog-actions">
                <button
                    class="btn"
                    :disabled="busy"
                    @click="emit('close')">
                    Cancel
                </button>
                <button
                    v-if="plan"
                    class="btn primary"
                    :disabled="!message.trim() || busy || plan.dirty"
                    @click="submit()">
                    <ThinkSpinner
                        v-if="busy"
                        compact />
                    {{ busy ? 'Squashing…' : `Squash ${plan.commits.length} commits` }}
                </button>
            </div>
        </div>
    </div>
</template>
