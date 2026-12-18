import { onBeforeUnmount, ref, type Ref } from 'vue'

/** A tab's layout box along the strip, in the strip's scroll coordinates. */
export interface TabSpan {
    left: number
    width: number
}

/**
 * Where the dragged tab (`from`) should move for a pointer at `x`, or null to stay put. The pointer's half of the tab under it
 * decides the side: left half = in front of it, right half = after it. Measured on layout boxes this is stable — after a swap the
 * pointer sits on the dragged tab itself or on the far half of the tab it passed, so it never swaps straight back.
 */
export function reorderTarget(spans: TabSpan[], from: number, x: number): number | null {
    const hovered = spans.findIndex(span => x >= span.left && x < span.left + span.width)
    if (hovered < 0 || hovered === from) return null
    const span = spans[hovered]
    const insertion = x < span.left + span.width / 2 ? hovered : hovered + 1
    const to = from < insertion ? insertion - 1 : insertion
    return to === from ? null : to
}

/** Pointer distance from the strip's edge that scrolls it, and the fastest step per frame (reached at the very edge). */
const EDGE_ZONE_PX = 40
const MAX_SCROLL_STEP_PX = 10

interface TabDragOptions {
    /** The scrolling strip that holds the tabs; it must be their offsetParent (positioned), as `useTabSlider` also needs. */
    strip: Ref<HTMLElement | null>
    tabSelector: string
    /** Tab keys in strip order. */
    keys: () => string[]
    reorder: (from: number, to: number) => void
    /** False pauses reordering (the strip still scrolls), e.g. while a tab is being renamed. */
    canReorder?: () => boolean
}

/**
 * Drag-to-reorder shared by the repo tabs and the terminal tabs. The order changes live while dragging; the strip handles
 * `dragover` itself, so the pointer is read against every tab's layout box (not the box a move animation is painting) and
 * the strip scrolls on its own while the pointer rests near an edge, carrying the dragged tab to tabs that were off screen.
 */
export function useTabDragReorder(options: TabDragOptions) {
    const draggingKey = ref<string | null>(null)
    let pointerX = 0
    let scrollStep = 0
    let scrollFrame = 0

    function moveDraggedTab() {
        const strip = options.strip.value
        const key = draggingKey.value
        if (!strip || !key || options.canReorder?.() === false) return
        const keys = options.keys()
        const from = keys.indexOf(key)
        if (from < 0) return
        // offsetLeft ignores the transform of the reorder slide, so a tab still sliding is measured where it will land.
        const spans = Array.from(strip.querySelectorAll<HTMLElement>(options.tabSelector), tab => ({
            left: tab.offsetLeft,
            width: tab.offsetWidth,
        }))
        if (spans.length !== keys.length) return
        const x = pointerX - strip.getBoundingClientRect().left - strip.clientLeft + strip.scrollLeft
        const to = reorderTarget(spans, from, x)
        if (to !== null) options.reorder(from, to)
    }

    function edgeScrollStep(strip: HTMLElement): number {
        if (strip.scrollWidth <= strip.clientWidth) return 0
        const rect = strip.getBoundingClientRect()
        const intoLeftZone = rect.left + EDGE_ZONE_PX - pointerX
        if (intoLeftZone > 0) return -Math.ceil((MAX_SCROLL_STEP_PX * Math.min(intoLeftZone, EDGE_ZONE_PX)) / EDGE_ZONE_PX)
        const intoRightZone = pointerX - (rect.right - EDGE_ZONE_PX)
        if (intoRightZone > 0) return Math.ceil((MAX_SCROLL_STEP_PX * Math.min(intoRightZone, EDGE_ZONE_PX)) / EDGE_ZONE_PX)
        return 0
    }

    function scrollTick() {
        scrollFrame = 0
        const strip = options.strip.value
        if (!strip || !scrollStep || !draggingKey.value) return
        const before = strip.scrollLeft
        strip.scrollLeft += scrollStep
        // Reached the end: stop until the pointer moves again.
        if (strip.scrollLeft === before) return
        // The strip moved under a resting pointer, so the tab under it changed.
        moveDraggedTab()
        scrollFrame = requestAnimationFrame(scrollTick)
    }

    function stopAutoScroll() {
        scrollStep = 0
        cancelAnimationFrame(scrollFrame)
        scrollFrame = 0
    }

    function onDragStart(key: string, event: DragEvent) {
        draggingKey.value = key
        if (event.dataTransfer) {
            event.dataTransfer.effectAllowed = 'move'
            event.dataTransfer.setData('text/plain', key)
        }
    }

    function onStripDragOver(event: DragEvent) {
        event.preventDefault()
        if (event.dataTransfer) event.dataTransfer.dropEffect = 'move'
        const strip = options.strip.value
        if (!strip || !draggingKey.value) return
        pointerX = event.clientX
        scrollStep = edgeScrollStep(strip)
        if (scrollStep && !scrollFrame) scrollFrame = requestAnimationFrame(scrollTick)
        moveDraggedTab()
    }

    function onStripDragLeave(event: DragEvent) {
        // dragleave also fires when the pointer crosses into a tab; only leaving the strip stops the scroll.
        if (options.strip.value?.contains(event.relatedTarget as Node | null)) return
        stopAutoScroll()
    }

    function endDrag() {
        draggingKey.value = null
        stopAutoScroll()
    }

    function onStripDrop(event: DragEvent) {
        event.preventDefault()
        endDrag()
    }

    onBeforeUnmount(stopAutoScroll)

    return { draggingKey, onDragStart, onStripDragOver, onStripDragLeave, onStripDrop, endDrag }
}
