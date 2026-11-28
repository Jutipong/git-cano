<script setup lang="ts">
    /** Identity row at the top of a context menu: says what the menu acts on (commit, branch, file…). */
    defineProps<{
        title: string
        subtitle?: string
        /** Tone class shared with menu rows: green / orange / blue / pink / purple / accent / danger. */
        tone?: string
        /** Monospace title for hashes and stash refs. */
        mono?: boolean
    }>()
</script>

<template>
    <div
        class="ctx-head"
        :class="tone">
        <span class="ctx-head-chip">
            <slot />
        </span>
        <div class="ctx-head-text">
            <div
                class="ctx-head-title"
                :class="{ mono }"
                :title="title">
                {{ title }}
            </div>
            <div
                v-if="subtitle"
                class="ctx-head-sub"
                :title="subtitle">
                {{ subtitle }}
            </div>
        </div>
    </div>
</template>
