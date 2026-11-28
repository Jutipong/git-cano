<script setup lang="ts">
    /** `labelledBy` names the switch after its row label (id of that element). */
    defineProps<{ modelValue: boolean; labelledBy: string; disabled?: boolean }>()

    const emit = defineEmits<{ (event: 'update:modelValue', value: boolean): void }>()
</script>

<!-- On/off switch for settings rows. -->
<template>
    <button
        type="button"
        class="app-switch"
        :class="{ on: modelValue }"
        role="switch"
        :aria-checked="modelValue"
        :aria-labelledby="labelledBy"
        :disabled="disabled"
        @click="emit('update:modelValue', !modelValue)" />
</template>
