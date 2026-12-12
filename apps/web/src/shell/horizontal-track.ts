function scrollHorizontally(track: HTMLElement, event: WheelEvent) {
  if (event.defaultPrevented || event.ctrlKey || event.metaKey || event.shiftKey || event.deltaX)
    return
  if (
    event.target instanceof Element &&
    event.target.closest("input, textarea, select, [contenteditable=true]")
  )
    return
  const before = track.scrollLeft
  track.scrollLeft += event.deltaY * wheelUnit(track, event)
  if (track.scrollLeft !== before) event.preventDefault()
}

function wheelUnit(track: HTMLElement, event: WheelEvent) {
  return event.deltaMode === WheelEvent.DOM_DELTA_LINE
    ? 32
    : event.deltaMode === WheelEvent.DOM_DELTA_PAGE
      ? track.clientWidth
      : 1
}

/** Preserve horizontal gestures and zoom. Consume vertical wheel input only when the track moves. */
export function bindHorizontalTrack(track: HTMLElement, surface = track) {
  const updateEdges = () => {
    track.toggleAttribute("data-more-left", track.scrollLeft > 0.5)
    track.toggleAttribute(
      "data-more-right",
      track.scrollWidth - track.clientWidth - track.scrollLeft > 0.5,
    )
  }

  const wheel = (event: WheelEvent) => {
    // Preserve native vertical scrolling over a tall header outside the track.
    if (
      surface.scrollHeight > surface.clientHeight &&
      event.target instanceof Node &&
      !track.contains(event.target)
    )
      return
    scrollHorizontally(track, event)
  }
  track.addEventListener("scroll", updateEdges)
  surface.addEventListener("wheel", wheel, { passive: false })
  return {
    updateEdges,
    disconnect() {
      track.removeEventListener("scroll", updateEdges)
      surface.removeEventListener("wheel", wheel)
    },
  }
}
