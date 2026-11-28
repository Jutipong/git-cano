<script setup lang="ts">
    import ILucideChevronsDownUp from '~icons/lucide/chevrons-down-up'
    import ILucideChevronsUpDown from '~icons/lucide/chevrons-up-down'

    defineProps<{
        allCollapsed: boolean
    }>()
    defineEmits<{
        (e: 'toggle'): void
    }>()
</script>

<template>
    <button
        class="collapse-all-btn"
        :class="{ 'all-collapsed': allCollapsed }"
        :title="allCollapsed ? 'Expand all folders' : 'Collapse all folders'"
        :aria-label="allCollapsed ? 'Expand all folders' : 'Collapse all folders'"
        @click.stop="$emit('toggle')">
        <i-lucide-chevrons-up-down
            v-if="allCollapsed"
            width="14"
            height="14" />
        <i-lucide-chevrons-down-up
            v-else
            width="14"
            height="14" />
    </button>
</template>
