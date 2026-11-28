<script setup lang="ts">
    import { errorMessage } from '@shared/errors'
    import { computed, inject, onMounted, reactive, ref, watch } from 'vue'
    import ILucideCheck from '~icons/lucide/check'
    import ILucideChevronDown from '~icons/lucide/chevron-down'
    import ILucideDownload from '~icons/lucide/download'
    import ILucideFlaskConical from '~icons/lucide/flask-conical'
    import ILucideSave from '~icons/lucide/save'

    import { useAiStore } from '../../stores/ai'
    import { useUiStore } from '../../stores/ui'
    import AppSwitch from '../AppSwitch.vue'
    import ThinkSpinner from '../ThinkSpinner.vue'

    import type { ToastKind } from '../../stores/uiTransient'
    import type { AiConfig, AiProvider, AiProviderConfig, GoModel } from '@shared/types'

    const notify = inject<(m: string, t?: ToastKind) => void>('notify', () => {})
    const ui = useUiStore()

    const ai = useAiStore()
    const PROVIDER_OPTIONS: { value: AiProvider; label: string; hint: string }[] = [
        { value: 'none', label: 'None', hint: 'AI features off' },
        { value: 'opencode-go', label: 'OpenCode Go', hint: 'Token from opencode.ai/auth' },
        { value: 'openrouter', label: 'OpenRouter', hint: 'Any model, key from openrouter.ai' },
    ]
    /** Per-provider wording for the credential + model rows; the fields themselves are shared. */
    const PROVIDER_FORM: Record<Exclude<AiProvider, 'none'>, { tokenLabel: string; placeholder: string; url: string; catalog: string }> = {
        'opencode-go': { tokenLabel: 'Token', placeholder: 'opencode token', url: 'https://opencode.ai/auth', catalog: 'OpenCode Go' },
        openrouter: { tokenLabel: 'API key', placeholder: 'sk-or-v1-...', url: 'https://openrouter.ai/keys', catalog: 'OpenRouter' },
    }
    const selectedProvider = ref<AiProvider>('opencode-go')
    const providerForm = computed(() => (selectedProvider.value === 'none' ? null : PROVIDER_FORM[selectedProvider.value]))
    const commitInstructions = ref('')
    const providerDrafts = reactive<Record<Exclude<AiProvider, 'none'>, AiProviderConfig>>({
        'opencode-go': { token: '', modelId: '', models: [] },
        openrouter: { token: '', modelId: '', models: [] },
    })
    const currentDraft = computed(() => (selectedProvider.value === 'none' ? null : providerDrafts[selectedProvider.value]))
    const modelQuery = ref('')
    const modelDropdownOpen = ref(false)
    const modelInput = ref<HTMLInputElement | null>(null)
    const aiToken = computed({
        get: () => currentDraft.value?.token ?? '',
        set: value => {
            const draft = currentDraft.value
            if (!draft || draft.token === value) return
            draft.token = value
            draft.modelId = ''
            draft.models = []
            modelQuery.value = ''
            modelOptions.value = []
            connectResult.value = null
            aiTestResult.value = null
        },
    })
    const aiModel = computed({
        get: () => currentDraft.value?.modelId ?? '',
        set: value => {
            if (currentDraft.value) currentDraft.value.modelId = value
        },
    })
    const aiTesting = ref(false)
    const aiTestResult = ref<{ ok: boolean; message: string } | null>(null)
    const connecting = ref(false)
    const connectResult = ref<{ ok: boolean; message: string } | null>(null)
    const modelOptions = ref<GoModel[]>([])
    const modelSelectOptions = computed(() => {
        const current = aiModel.value.trim()
        if (!current) return modelOptions.value
        const known = modelOptions.value.some(m => m.id === current)
        return known ? modelOptions.value : [{ id: current, name: current }, ...modelOptions.value]
    })
    const filteredModelOptions = computed(() => {
        const query = modelQuery.value.trim().toLowerCase()
        return modelSelectOptions.value.filter(model => `${model.name} ${model.id}`.toLowerCase().includes(query))
    })
    const modelDropdownStyle = computed(() => {
        const rect = modelInput.value?.getBoundingClientRect()
        if (!rect) return {}
        const maxHeight = 360
        const openAbove = window.innerHeight - rect.bottom < maxHeight + 12 && rect.top > maxHeight / 2
        const availableHeight = openAbove ? rect.top - 12 : window.innerHeight - rect.bottom - 12
        const height = Math.max(64, Math.min(maxHeight, availableHeight))
        return {
            left: `${rect.left}px`,
            width: `${rect.width}px`,
            maxHeight: `${height}px`,
            ...(openAbove ? { bottom: `${window.innerHeight - rect.top + 4}px` } : { top: `${rect.bottom + 4}px` }),
        }
    })

    function onModelInput(event: Event) {
        const input = event.target
        if (!(input instanceof HTMLInputElement)) return
        modelQuery.value = input.value
        if (input.value !== aiModel.value) aiModel.value = ''
        modelDropdownOpen.value = true
    }

    function selectModel(model: GoModel) {
        aiModel.value = model.id
        modelQuery.value = model.id
        modelDropdownOpen.value = false
    }

    function closeModelDropdown() {
        window.setTimeout(() => {
            modelDropdownOpen.value = false
        }, 120)
    }

    let aiLoaded = false
    async function loadAiTab() {
        if (aiLoaded) return
        aiLoaded = true
        try {
            await ai.load()
            selectedProvider.value = ai.config.provider
            commitInstructions.value = ai.config.commitInstructions ?? ''
            Object.assign(providerDrafts['opencode-go'], ai.config.opencodeGo)
            Object.assign(providerDrafts.openrouter, ai.config.openrouter)
            modelOptions.value = selectedProvider.value === 'none' ? [] : [...providerDrafts[selectedProvider.value].models]
            modelQuery.value = aiModel.value
        } catch {}
    }

    watch(selectedProvider, () => {
        modelOptions.value = selectedProvider.value === 'none' ? [] : [...providerDrafts[selectedProvider.value].models]
        modelQuery.value = aiModel.value
        modelDropdownOpen.value = false
        connectResult.value = null
        aiTestResult.value = null
    })

    function currentConfig(): AiConfig {
        return {
            provider: selectedProvider.value,
            commitInstructions: commitInstructions.value.trim().slice(0, 2000),
            opencodeGo: {
                ...providerDrafts['opencode-go'],
                models: providerDrafts['opencode-go'].models.map(model => ({ ...model })),
            },
            openrouter: {
                ...providerDrafts.openrouter,
                models: providerDrafts.openrouter.models.map(model => ({ ...model })),
            },
        }
    }

    async function connectProvider() {
        if (selectedProvider.value === 'none' || !aiToken.value.trim() || connecting.value) return
        connecting.value = true
        connectResult.value = null
        try {
            const models = await window.api.ai.listModels(selectedProvider.value, aiToken.value.trim())
            if (models.length === 0) {
                connectResult.value = { ok: false, message: 'Provider returned no models' }
            } else {
                const seen = new Set<string>()
                const uniqueModels = models.filter(m => {
                    if (seen.has(m.id)) return false
                    seen.add(m.id)
                    return true
                })
                providerDrafts[selectedProvider.value].models = uniqueModels
                modelOptions.value = uniqueModels
                await ai.save(currentConfig())
                connectResult.value = { ok: true, message: `Loaded — ${uniqueModels.length} models available` }
            }
        } catch (error) {
            connectResult.value = { ok: false, message: errorMessage(error) }
        } finally {
            connecting.value = false
        }
    }

    async function testAi() {
        if (!aiToken.value.trim() || !aiModel.value.trim()) return
        aiTesting.value = true
        aiTestResult.value = null
        try {
            const result = await window.api.ai.test(selectedProvider.value, aiToken.value.trim(), aiModel.value.trim())
            if (result.ok) {
                aiTestResult.value = result
                await ai.save(currentConfig())
            } else {
                notify(result.message, 'error')
            }
        } catch (error) {
            notify(errorMessage(error), 'error')
        } finally {
            aiTesting.value = false
        }
    }

    // Saving keeps the dialog open (product decision) — the toast confirms it and the user can keep adjusting.
    async function saveAi() {
        try {
            await ai.save(currentConfig())
            notify('AI settings saved', 'success')
        } catch (error) {
            notify(errorMessage(error), 'error')
        }
    }

    onMounted(loadAiTab)
</script>

<template>
    <section class="settings-group">
        <h3
            id="ai-provider-label"
            class="settings-group-label">
            Provider
        </h3>
        <div class="settings-card">
            <div
                class="settings-choice-grid"
                role="group"
                aria-labelledby="ai-provider-label">
                <button
                    v-for="option in PROVIDER_OPTIONS"
                    :key="option.value"
                    type="button"
                    class="settings-choice-card"
                    :class="{ active: selectedProvider === option.value }"
                    :aria-pressed="selectedProvider === option.value"
                    @click="selectedProvider = option.value">
                    <span class="settings-choice-title">
                        {{ option.label }}
                        <i-lucide-check
                            class="settings-choice-check"
                            width="13"
                            height="13" />
                    </span>
                    <span class="settings-choice-hint">{{ option.hint }}</span>
                </button>
            </div>

            <template v-if="providerForm">
                <div class="settings-row stack">
                    <div class="settings-row-text">
                        <span
                            id="ai-token-label"
                            class="settings-row-label"
                            >{{ providerForm.tokenLabel }}</span
                        >
                        <span class="settings-row-hint">
                            Get one at
                            <a
                                :href="providerForm.url"
                                target="_blank"
                                rel="noopener noreferrer"
                                class="ai-link"
                                >{{ providerForm.url.replace('https://', '') }}</a
                            >.
                        </span>
                    </div>
                    <div class="ai-token-row">
                        <input
                            v-model="aiToken"
                            type="password"
                            :placeholder="providerForm.placeholder"
                            autocomplete="off"
                            aria-labelledby="ai-token-label" />
                        <button
                            class="btn"
                            :disabled="!aiToken.trim() || connecting"
                            @click="connectProvider()">
                            <ThinkSpinner
                                v-if="connecting"
                                compact />
                            <i-lucide-download
                                v-else
                                width="13"
                                height="13" />
                            {{ connecting ? 'Getting models…' : 'Get models' }}
                        </button>
                    </div>
                    <span
                        v-if="connectResult"
                        class="ai-test-result"
                        :class="connectResult.ok ? 'ok' : 'err'"
                        >{{ connectResult.message }}</span
                    >
                </div>
                <div class="settings-row">
                    <div class="settings-row-text">
                        <span
                            id="ai-model-label"
                            class="settings-row-label"
                            >Model</span
                        >
                        <span class="settings-row-hint"
                            >{{ modelOptions.length }} models from the {{ providerForm.catalog }} catalog — Get models refreshes the list.</span
                        >
                    </div>
                    <div class="ai-model-picker">
                        <input
                            ref="modelInput"
                            :value="modelQuery"
                            type="text"
                            placeholder="Search models"
                            autocomplete="off"
                            aria-labelledby="ai-model-label"
                            @input="onModelInput"
                            @focus="modelDropdownOpen = true"
                            @blur="closeModelDropdown"
                            @keydown.escape.stop="modelDropdownOpen = false" />
                        <div
                            v-if="modelDropdownOpen"
                            class="ai-model-options"
                            :style="modelDropdownStyle">
                            <button
                                v-for="m in filteredModelOptions"
                                :key="m.id"
                                type="button"
                                class="ai-model-option"
                                @mousedown.prevent="selectModel(m)">
                                <span class="ai-model-name"
                                    >{{ m.name
                                    }}<em
                                        v-if="m.free"
                                        class="ai-model-free"
                                        >Free</em
                                    ></span
                                >
                                <small>{{ m.id }}</small>
                            </button>
                            <span
                                v-if="filteredModelOptions.length === 0"
                                class="ai-model-empty"
                                >No models found</span
                            >
                        </div>
                        <i-lucide-chevron-down
                            class="ai-select-caret"
                            width="14"
                            height="14" />
                    </div>
                </div>
            </template>
        </div>
    </section>

    <section class="settings-group">
        <h3 class="settings-group-label">Commit message</h3>
        <div class="settings-card">
            <div
                v-if="selectedProvider !== 'none'"
                class="settings-row stack">
                <div class="settings-row-text">
                    <span
                        id="ai-instructions-label"
                        class="settings-row-label"
                        >Custom instructions</span
                    >
                    <span class="settings-row-hint">Appended to the built-in style rules on every generation.</span>
                </div>
                <textarea
                    v-model="commitInstructions"
                    rows="3"
                    maxlength="2000"
                    placeholder="e.g. Always include a scope like (api) or (ui). Use Thai for the description."
                    autocomplete="off"
                    aria-labelledby="ai-instructions-label" />
            </div>
            <div class="settings-row">
                <div class="settings-row-text">
                    <span
                        id="format-before-label"
                        class="settings-row-label"
                        >Format before generating</span
                    >
                    <span class="settings-row-hint">
                        When enabled, the repository's format command runs first if it has an <code>.oxfmtrc.json</code>; otherwise the
                        message is generated as-is. Formatting worktree files cannot affect a staged-only message, so it applies to the Auto
                        Commit modes and is skipped for Generate Only.
                    </span>
                </div>
                <AppSwitch
                    v-model="ui.formatBeforeGenerate"
                    labelled-by="format-before-label" />
            </div>
        </div>
    </section>

    <div class="settings-footer">
        <template v-if="selectedProvider !== 'none'">
            <button
                class="btn success"
                :disabled="!aiToken.trim() || !aiModel.trim() || aiTesting"
                @click="testAi()">
                <i-lucide-flask-conical
                    v-if="!aiTesting"
                    width="13"
                    height="13" />
                <ThinkSpinner
                    v-else
                    compact />
                {{ aiTesting ? 'Testing…' : 'Test connection' }}
            </button>
            <span
                v-if="aiTestResult?.ok"
                class="ai-test-result ok"
                >{{ aiTestResult.message }}</span
            >
        </template>
        <span
            v-else
            class="settings-footer-note"
            >AI features are disabled. Pick a provider to enable commit-message generation.</span
        >
        <span class="spacer" />
        <button
            class="btn primary"
            :disabled="aiTesting"
            @click="saveAi()">
            <i-lucide-save
                width="13"
                height="13" />
            Save
        </button>
    </div>
</template>
