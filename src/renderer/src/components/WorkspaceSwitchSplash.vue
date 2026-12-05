<script setup lang="ts">
    import { computed } from 'vue'

    const props = defineProps<{
        from: string
        to: string
        opened: number
        total: number
    }>()

    const progressText = computed(() => {
        if (props.total === 0) return 'No repositories yet'
        const noun = props.total === 1 ? 'repository' : 'repositories'
        return `Opened ${props.opened} / ${props.total} ${noun}`
    })

    function initial(name: string) {
        return name.charAt(0).toUpperCase()
    }
</script>

<template>
    <div class="splash-card ws-switch">
        <svg
            class="ws-switch-graph"
            width="220"
            height="96"
            viewBox="0 0 220 96"
            aria-hidden="true">
            <path
                pathLength="100"
                stroke="var(--pink)"
                d="M14 66 H206" />
            <path
                pathLength="100"
                stroke="var(--green)"
                d="M54 66 C74 66 74 28 94 28 H142 C162 28 162 66 182 66"
                style="animation-delay: 0.15s" />
            <circle
                cx="14"
                cy="66"
                r="6"
                stroke="var(--pink)" />
            <circle
                cx="54"
                cy="66"
                r="6"
                stroke="var(--pink)"
                style="animation-delay: 0.15s" />
            <circle
                cx="98"
                cy="28"
                r="6"
                stroke="var(--green)"
                style="animation-delay: 0.35s" />
            <circle
                cx="138"
                cy="28"
                r="6"
                stroke="var(--green)"
                style="animation-delay: 0.5s" />
            <circle
                cx="182"
                cy="66"
                r="6"
                stroke="var(--pink)"
                style="animation-delay: 0.65s" />
            <circle
                cx="206"
                cy="66"
                r="6"
                stroke="var(--teal)"
                style="animation-delay: 0.75s" />
        </svg>
        <div class="ws-switch-route">
            <span class="ws-switch-pill">
                <span
                    class="workspace-avatar"
                    aria-hidden="true"
                    >{{ initial(from) }}</span
                >
                <span class="ws-switch-name">{{ from }}</span>
            </span>
            <span aria-hidden="true">→</span>
            <span class="ws-switch-pill to">
                <span
                    class="workspace-avatar"
                    aria-hidden="true"
                    >{{ initial(to) }}</span
                >
                <span class="ws-switch-name">{{ to }}</span>
            </span>
        </div>
        <span class="splash-muted">{{ progressText }}</span>
    </div>
</template>
