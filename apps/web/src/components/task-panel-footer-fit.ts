import { type RefObject, useCallback, useLayoutEffect, useState } from "react"

type TaskPanelFooterFit = Readonly<{
  /** The footer follows the fields inside one scroller instead of staying pinned. */
  flow: boolean
  /** Flow layout with content below the visible area: show the scroll cue. */
  more: boolean
}>

function needsFlowLayout(element: HTMLElement) {
  const header = element.querySelector<HTMLElement>(":scope > [data-slot='task-panel-header']")
  const footer = element.querySelector<HTMLElement>(":scope > [data-slot='task-panel-footer']")
  const content = element.querySelector<HTMLElement>(":scope > [data-slot='task-panel-content']")
  // Text reviews can keep decisions pinned with a shorter scrollport than editable fields.
  const minimumFieldScrollport = content
    ? Number.parseFloat(getComputedStyle(content).minHeight)
    : 0
  const chrome = (header?.offsetHeight ?? 0) + (footer?.offsetHeight ?? 0)
  return (
    footer !== null &&
    element.clientHeight > 0 &&
    chrome + minimumFieldScrollport > element.clientHeight + 0.5
  )
}

/**
 * Pins the footer whenever the header, the minimum field scrollport and the footer fit the task
 * window. Otherwise the whole window scrolls as one region with the footer after the fields.
 * The minimum comes from the same CSS in either layout, independent of the current content height.
 */
export function useTaskPanelFooterFit(layout: RefObject<HTMLDivElement | null>) {
  const [fit, setFit] = useState<TaskPanelFooterFit>({ flow: false, more: false })
  const measure = useCallback(() => {
    const element = layout.current
    if (!element) return
    const flow = needsFlowLayout(element)
    const more = flow && element.scrollTop + element.clientHeight < element.scrollHeight - 1
    setFit((current) => (current.flow === flow && current.more === more ? current : { flow, more }))
  }, [layout])
  useLayoutEffect(() => {
    measure()
    const element = layout.current
    if (!element || typeof ResizeObserver === "undefined") return
    const observer = new ResizeObserver(measure)
    observer.observe(element)
    for (const child of element.children) observer.observe(child)
    return () => observer.disconnect()
  }, [layout, measure])
  return { ...fit, onScroll: measure }
}
