<script setup lang="ts">
    import { computed, inject, onMounted, ref, useTemplateRef } from 'vue'
    import ILucideExternalLink from '~icons/lucide/external-link'

    import { compareVersions, useUpdaterStore } from '../stores/updater'
    import { parseReleaseNotes } from '../utils/changelog'
    import { useModalA11y } from '../utils/modalA11y'
    import CloseXIcon from './CloseXIcon.vue'
    import ThinkSpinner from './ThinkSpinner.vue'

    const emit = defineEmits<{ (e: 'close'): void }>()
    const notify = inject<(m: string, t?: 'success' | 'error') => void>('notify', () => {})
    const dialog = useTemplateRef<HTMLElement>('dialog')

    useModalA11y({
        active: () => true,
        container: dialog,
        onClose: () => emit('close'),
    })

    const updater = useUpdaterStore()
    const picked = ref<string | null>(null)

    onMounted(() => {
        // currentVersion may be empty when no update check has run yet this session.
        void window.api
            .getVersion()
            .then(current => {
                if (current) updater.currentVersion = current
            })
            .catch(() => {})
        void updater.loadReleases()
    })

    function isCurrent(version: string): boolean {
        return !!updater.currentVersion && compareVersions(version, updater.currentVersion) === 0
    }

    function isNewer(version: string): boolean {
        return !!updater.currentVersion && compareVersions(version, updater.currentVersion) > 0
    }

    /** An update was found by a check (or is downloading / staged) — only then does the footer offer it. */
    const updatePending = computed(() => updater.status === 'available' || updater.status === 'downloading' || updater.status === 'downloaded')

    /** Opens on the update waiting to be installed, else on the installed version, else on the newest release. */
    const selected = computed(() => {
        const list = updater.releases
        if (picked.value) return list.find(release => release.version === picked.value) ?? null
        return (updatePending.value ? list.find(release => isNewer(release.version)) : undefined) ?? list.find(release => isCurrent(release.version)) ?? list[0] ?? null
    })
    const sections = computed(() => (selected.value ? parseReleaseNotes(selected.value.body) : []))
    const selectedIsUpdate = computed(() => !!selected.value && isNewer(selected.value.version) && updatePending.value)

    function badgeOf(version: string): string {
        if (isCurrent(version)) return 'installed'
        if (isNewer(version)) return 'new'
        return ''
    }

    function releasedOn(iso: string): string {
        const date = new Date(iso)
        return Number.isNaN(date.getTime()) ? '' : date.toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric' })
    }

    function kindTone(kind: string): string {
        const value = kind.toLowerCase()
        if (value.includes('fix') || value.includes('bug')) return 'fix'
        if (value.includes('break')) return 'breaking'
        return 'improve'
    }

    function openReleasePage() {
        const url = selected.value?.htmlUrl || updater.releaseUrl
        if (url) void window.api.openReleasePage(url)
    }
</script>

<template>
    <div class="confirm-dialog-overlay">
        <div
            ref="dialog"
            class="confirm-dialog changelog-modal"
            role="dialog"
            aria-modal="true"
            aria-labelledby="changelog-modal-title"
            tabindex="-1">
            <button
                class="icon-btn danger commit-close-btn changelog-close"
                title="Close"
                aria-label="Close"
                @click="emit('close')">
                <CloseXIcon />
            </button>
            <nav
                class="changelog-nav"
                aria-label="Versions">
                <strong
                    id="changelog-modal-title"
                    class="changelog-nav-title"
                    >What's new</strong
                >
                <button
                    v-for="release in updater.releases"
                    :key="release.version"
                    class="changelog-version"
                    :class="{ active: selected?.version === release.version }"
                    :aria-current="selected?.version === release.version ? 'true' : undefined"
                    @click="picked = release.version">
                    <span class="changelog-version-name">{{ release.version }}</span>
                    <span
                        v-if="badgeOf(release.version)"
                        class="changelog-badge"
                        :class="badgeOf(release.version)"
                        >{{ badgeOf(release.version) }}</span
                    >
                </button>
            </nav>
            <div class="changelog-pane">
                <div
                    v-if="updater.releasesLoading"
                    class="changelog-loading">
                    <ThinkSpinner suffix="Loading release notes…" />
                </div>
                <p
                    v-else-if="!selected"
                    class="changelog-empty">
                    Could not load release notes.
                </p>
                <template v-else>
                    <div class="changelog-head">
                        <strong>{{ selected.name }}</strong>
                        <span>
                            {{ releasedOn(selected.publishedAt) ? `Released ${releasedOn(selected.publishedAt)}` : selected.version }}
                            <template v-if="isCurrent(selected.version)"> · installed</template>
                            <template v-else-if="selectedIsUpdate"> · ready to install</template>
                        </span>
                    </div>
                    <div class="changelog-body">
                        <p
                            v-if="!sections.length"
                            class="changelog-empty">
                            This release has no notes.
                        </p>
                        <section
                            v-for="(section, sectionIndex) in sections"
                            :key="sectionIndex"
                            class="changelog-section">
                            <h3
                                v-if="section.area"
                                class="changelog-area">
                                {{ section.area }}
                            </h3>
                            <div
                                v-for="(group, groupIndex) in section.groups"
                                :key="groupIndex"
                                class="changelog-group"
                                :class="kindTone(group.kind)">
                                <span
                                    v-if="group.kind"
                                    class="changelog-kind"
                                    >{{ group.kind }}</span
                                >
                                <ul>
                                    <li
                                        v-for="(item, itemIndex) in group.items"
                                        :key="itemIndex">
                                        {{ item }}
                                    </li>
                                </ul>
                            </div>
                        </section>
                    </div>
                </template>
                <div class="changelog-actions">
                    <button
                        v-if="selected?.htmlUrl || updater.releaseUrl"
                        class="btn"
                        @click="openReleasePage">
                        <i-lucide-external-link
                            width="13"
                            height="13" />
                        View on GitHub
                    </button>
                    <span class="spacer" />
                    <button
                        class="btn"
                        @click="emit('close')">
                        {{ selectedIsUpdate ? 'Later' : 'Close' }}
                    </button>
                    <template v-if="selectedIsUpdate">
                        <button
                            v-if="updater.status === 'downloaded'"
                            class="btn success"
                            @click="updater.installUpdate(notify)">
                            Install &amp; restart
                        </button>
                        <button
                            v-else-if="updater.status === 'downloading'"
                            class="btn success"
                            disabled>
                            <ThinkSpinner compact />
                            Downloading {{ Math.round(updater.progress) }}%
                        </button>
                        <button
                            v-else
                            class="btn success"
                            @click="updater.downloadUpdate(notify)">
                            {{ updater.canAuto === false ? 'Open release page' : 'Download update' }}
                        </button>
                    </template>
                </div>
            </div>
        </div>
    </div>
</template>
