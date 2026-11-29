<script setup lang="ts">
    import ILucideTerminal from '~icons/lucide/terminal'

    /** Terminal icon with a live-shell total badge on its corner (panel graph toolbar and repo tabs). */
    defineProps<{ count: number; title?: string }>()
</script>

<template>
    <span
        class="terminal-count-icon"
        :title="title">
        <i-lucide-terminal
            width="14"
            height="14" />
        <span
            v-if="count"
            class="terminal-count-badge"
            aria-hidden="true"
            >{{ count }}</span
        >
    </span>
</template>
