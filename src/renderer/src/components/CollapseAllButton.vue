<script setup lang="ts">
    import IClarityCollapseLine from '~icons/clarity/collapse-line'
    import ILucideChevronsDownUp from '~icons/lucide/chevrons-down-up'
    import ILucideChevronsUpDown from '~icons/lucide/chevrons-up-down'

    defineProps<{
        allCollapsed: boolean
        /** Sidebar toolbar variant: plain lucide chevrons (collapse / expand) replace the bordered shell. */
        toolbar?: boolean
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
            v-if="toolbar && allCollapsed"
            width="14"
            height="14" />
        <i-lucide-chevrons-down-up
            v-else-if="toolbar"
            width="14"
            height="14" />
        <i-clarity-collapse-line
            v-else
            width="13"
            height="13" />
    </button>
</template>
