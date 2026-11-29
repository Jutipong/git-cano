import { computed, onBeforeUnmount, onMounted, ref, watch, type Ref } from 'vue'

interface TabSliderBox {
    x: number
    y: number
    width: number
    height: number
    visible: boolean
    animate: boolean
}

/**
 * Sliding active-tab ring shared by the repo tabs and the terminal tabs: one `.tab-slider` element placed
 * before the tabs inside their (positioned) strip, moved onto the `<tabSelector>.active` tab and tinted with `tone`.
 * `watchSource` should change whenever the active tab or the tab list changes.
 */
export function useTabSlider(container: Ref<HTMLElement | null>, tabSelector: string, watchSource: () => unknown, tone: () => string) {
    const activeSelector = `${tabSelector}.active`
    const box = ref<TabSliderBox>({ x: 0, y: 0, width: 0, height: 0, visible: false, animate: false })

    function place() {
        const active = container.value?.querySelector<HTMLElement>(activeSelector)
        // A hidden strip measures 0 wide: treat it as gone, so the ring lands in place when it shows again.
        if (!active || !active.offsetWidth) {
            box.value.visible = false
            return
        }
        // The first placement lands in place; only later moves slide.
        const firstShow = !box.value.visible
        box.value = {
            x: active.offsetLeft,
            y: active.offsetTop,
            width: active.offsetWidth,
            height: active.offsetHeight,
            visible: true,
            animate: !firstShow,
        }
        if (firstShow) requestAnimationFrame(() => (box.value.animate = true))
    }

    // Every tab is watched, not just the active one: a rename or a badge on an earlier tab moves the active tab
    // without resizing it. Font size and zoom resize them all.
    const tabObserver = new ResizeObserver(() => place())

    function followActiveTab() {
        tabObserver.disconnect()
        place()
        container.value?.querySelectorAll(tabSelector).forEach(tab => tabObserver.observe(tab))
    }

    watch(watchSource, followActiveTab, { flush: 'post' })
    onMounted(followActiveTab)
    onBeforeUnmount(() => tabObserver.disconnect())

    const sliderVisible = computed(() => box.value.visible)
    const sliderClass = computed(() => ({ animate: box.value.animate }))
    const sliderStyle = computed(() => ({
        '--slider-x': `${box.value.x}px`,
        '--slider-y': `${box.value.y}px`,
        '--slider-w': `${box.value.width}px`,
        '--slider-h': `${box.value.height}px`,
        '--slider-tone': tone(),
    }))
    return { sliderVisible, sliderClass, sliderStyle }
}
