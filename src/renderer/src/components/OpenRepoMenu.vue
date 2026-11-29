<script setup lang="ts">
    import ILucideFolderPlus from '~icons/lucide/folder-plus'

    defineProps<{ label: string }>()
    const emit = defineEmits<{ (e: 'open'): void }>()

    function open() {
        emit('open')
    }
</script>

<template>
    <div class="open-repo-wrap">
        <button
            class="btn primary"
            aria-haspopup="dialog"
            @click="open()">
            <i-lucide-folder-plus
                width="15"
                height="15" />
            {{ label }}
        </button>
    </div>
</template>
