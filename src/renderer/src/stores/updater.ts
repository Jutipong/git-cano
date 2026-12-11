import { errorMessage } from '@shared/errors'
import { defineStore } from 'pinia'
import { ref } from 'vue'

export type UpdaterStatus = 'idle' | 'checking' | 'available' | 'downloading' | 'downloaded' | 'up-to-date' | 'error'

// One list serves the update check and What's new: `/releases/latest` cannot be used, the newest release may be the other app's line
// (see releasesForApp). 50 keeps this app's releases in reach while the other line publishes.
const RELEASE_LIST_URL = 'https://api.github.com/repos/Jutipong/git-cano/releases?per_page=50'
/** How many releases the What's new list shows. */
const WHATS_NEW_COUNT = 10

export interface ReleaseNote {
    version: string
    name: string
    body: string
    htmlUrl: string
    /** ISO date, empty when GitHub gave none. */
    publishedAt: string
}

/** The fields of a GitHub release this store reads. */
export interface GitHubRelease {
    tag_name?: string
    name?: string
    body?: string
    html_url?: string
    published_at?: string
    draft?: boolean
    prerelease?: boolean
}

function majorOf(version: string): number {
    return Number.parseInt(version.trim().replace(/^v/i, ''), 10) || 0
}

/**
 * The releases this app may see, newest first. Each app stays on its own major line — the Electron app ships 1.x and stops there, the
 * Tauri app starts at 2.x — so neither is ever offered the other's releases. Drafts never count, and pre-releases only for a build that is
 * itself a pre-release.
 */
export function releasesForApp<T extends GitHubRelease>(list: T[], current: string): T[] {
    const major = majorOf(current)
    const wantsPrereleases = current.includes('-')
    return list
        .filter(release => !release.draft && release.tag_name && majorOf(release.tag_name) === major)
        .filter(release => wantsPrereleases || !release.prerelease)
        .sort((a, b) => compareVersions(String(b.tag_name), String(a.tag_name)))
}

export function compareVersions(a: string, b: string): number {
    const norm = (v: string) =>
        v
            .trim()
            .replace(/^v/i, '')
            .split('-')[0]
            .split('.')
            .map(n => Number.parseInt(n, 10) || 0)
    const pa = norm(a)
    const pb = norm(b)
    for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
        const diff = (pa[i] ?? 0) - (pb[i] ?? 0)
        if (diff !== 0) return diff > 0 ? 1 : -1
    }
    const preA = a.includes('-') ? 0 : 1
    const preB = b.includes('-') ? 0 : 1
    if (preA !== preB) return preA > preB ? 1 : -1
    return preA === 0 ? comparePrerelease(a, b) : 0
}

/** Semver pre-release order, so `2.0.0-preview.2` beats `2.0.0-preview.1`: numeric parts by value, numbers before words. */
function comparePrerelease(a: string, b: string): number {
    const parts = (v: string) => v.slice(v.indexOf('-') + 1).split('.')
    const pa = parts(a)
    const pb = parts(b)
    for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
        if (pa[i] === undefined) return -1
        if (pb[i] === undefined) return 1
        const numA = /^\d+$/.test(pa[i]) ? Number(pa[i]) : null
        const numB = /^\d+$/.test(pb[i]) ? Number(pb[i]) : null
        if (numA !== null && numB !== null && numA !== numB) return numA > numB ? 1 : -1
        if ((numA === null) !== (numB === null)) return numA === null ? 1 : -1
        if (pa[i] !== pb[i]) return pa[i] > pb[i] ? 1 : -1
    }
    return 0
}

/**
 * Shared update-check state. Not persisted — every launch starts at `idle` so the sidebar update button stays hidden until a check finds a
 * newer release.
 *
 * Setup .exe (installed Windows) additionally supports in-app download/install via electron-updater (`downloading` → `downloaded`); macOS
 * stays manual and falls back to opening the release page.
 */
export const useUpdaterStore = defineStore('updater', () => {
    const status = ref<UpdaterStatus>('idle')
    const currentVersion = ref('')
    const latestVersion = ref('')
    const releaseUrl = ref('')
    const lastCheckedAt = ref<number | null>(null)
    const error = ref<string | null>(null)
    const progress = ref(0)
    const downloadedVersion = ref('')
    /** Null until the main process answers — true only for installed Windows. */
    const canAuto = ref<boolean | null>(null)
    /** Changelog modal visibility — the single flag behind the auto-open, Settings and Window menu. */
    const changelogOpen = ref(false)
    /** Recent releases (newest first) for the What's new modal, loaded on demand. Empty = not loaded or unavailable. */
    const releases = ref<ReleaseNote[]>([])
    const releasesLoading = ref(false)
    let eventsStarted = false

    async function checkForUpdate(announce = false, notify?: (m: string, t?: 'success' | 'error') => void): Promise<void> {
        if (status.value === 'checking' || status.value === 'downloading' || status.value === 'downloaded') return
        status.value = 'checking'
        error.value = null
        try {
            const current = await window.api.getVersion()
            currentVersion.value = current
            const res = await fetch(RELEASE_LIST_URL, { headers: { Accept: 'application/vnd.github+json' } })
            if (!res.ok) throw new Error(`GitHub responded ${res.status}`)
            const data = releasesForApp((await res.json()) as GitHubRelease[], current)[0]
            if (!data) {
                status.value = 'up-to-date'
                lastCheckedAt.value = Date.now()
                return
            }
            const latest = String(data.tag_name).trim()
            latestVersion.value = latest
            releaseUrl.value = typeof data.html_url === 'string' ? data.html_url : ''
            lastCheckedAt.value = Date.now()
            if (compareVersions(latest, current) > 0) {
                status.value = 'available'
                if (announce) notify?.(`Update available: ${latest} (you have v${current})`, 'success')
            } else {
                status.value = 'up-to-date'
            }
        } catch (err) {
            const message = errorMessage(err)
            status.value = 'error'
            error.value = message
            if (announce) notify?.(`Update check failed: ${message}`, 'error')
        }
    }

    async function ensureAutoSupport(): Promise<boolean> {
        if (canAuto.value !== null) return canAuto.value
        try {
            canAuto.value = await window.api.updateCanAuto()
        } catch {
            canAuto.value = false
        }
        return canAuto.value
    }

    function startUpdateEvents(): void {
        if (eventsStarted) return
        eventsStarted = true
        window.api.onUpdateProgress(p => {
            if (status.value === 'downloading') progress.value = p.percent
        })
        window.api.onUpdateDownloaded(({ version }) => {
            downloadedVersion.value = version
            progress.value = 100
            status.value = 'downloaded'
        })
        window.api.onUpdateError(message => {
            if (status.value !== 'downloading') return
            status.value = 'available'
            error.value = message
        })
    }

    /**
     * The latest releases (GitHub release bodies) for the What's new version list. Loaded once per session; a failure leaves the list
     * empty so the modal can say so instead of raising an error dialog.
     */
    async function loadReleases(): Promise<void> {
        if (releasesLoading.value || releases.value.length) return
        releasesLoading.value = true
        try {
            const res = await fetch(RELEASE_LIST_URL, { headers: { Accept: 'application/vnd.github+json' } })
            if (!res.ok) throw new Error(`GitHub responded ${res.status}`)
            const current = currentVersion.value || (await window.api.getVersion())
            currentVersion.value = current
            releases.value = releasesForApp((await res.json()) as GitHubRelease[], current)
                .slice(0, WHATS_NEW_COUNT)
                .map(release => ({
                    version: String(release.tag_name),
                    name: String(release.name || release.tag_name),
                    body: String(release.body ?? ''),
                    htmlUrl: typeof release.html_url === 'string' ? release.html_url : '',
                    publishedAt: typeof release.published_at === 'string' ? release.published_at : '',
                }))
        } catch {
            releases.value = []
        } finally {
            releasesLoading.value = false
        }
    }

    /** Manual fallback for macOS / dev — opens the release page in a browser. */
    async function openRelease(notify?: (m: string, t?: 'success' | 'error') => void): Promise<void> {
        if (!releaseUrl.value) {
            notify?.('No release page found yet', 'error')
            return
        }
        try {
            await window.api.openReleasePage(releaseUrl.value)
        } catch (err) {
            notify?.(errorMessage(err), 'error')
        }
    }

    async function downloadUpdate(notify?: (m: string, t?: 'success' | 'error') => void): Promise<void> {
        startUpdateEvents()
        const auto = await ensureAutoSupport()
        if (!auto) {
            void openRelease(notify)
            return
        }
        if (status.value === 'downloading' || status.value === 'downloaded') return
        status.value = 'downloading'
        progress.value = 0
        error.value = null
        try {
            // The tag the check found: the Tauri app reads that release's feed instead of `releases/latest` (another line's release).
            const version = await window.api.updateDownload(latestVersion.value)
            downloadedVersion.value = version || latestVersion.value
            progress.value = 100
            status.value = 'downloaded'
            notify?.(`Update downloaded — restart to install ${downloadedVersion.value}`, 'success')
        } catch (err) {
            status.value = 'available'
            error.value = errorMessage(err)
            notify?.(`Download failed: ${error.value}`, 'error')
        }
    }

    async function installUpdate(notify?: (m: string, t?: 'success' | 'error') => void): Promise<void> {
        try {
            await window.api.updateInstall()
        } catch (err) {
            notify?.(errorMessage(err), 'error')
        }
    }

    return {
        status,
        currentVersion,
        latestVersion,
        releaseUrl,
        lastCheckedAt,
        error,
        progress,
        downloadedVersion,
        canAuto,
        changelogOpen,
        releases,
        releasesLoading,
        checkForUpdate,
        ensureAutoSupport,
        startUpdateEvents,
        loadReleases,
        downloadUpdate,
        installUpdate,
        openRelease,
    }
})
