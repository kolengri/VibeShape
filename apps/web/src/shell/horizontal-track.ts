function scrollHorizontally(event: WheelEvent) {
  const track = event.currentTarget
  if (!(track instanceof HTMLElement) || event.ctrlKey || event.shiftKey || event.deltaX) return
  const unit =
    event.deltaMode === WheelEvent.DOM_DELTA_LINE
      ? 32
      : event.deltaMode === WheelEvent.DOM_DELTA_PAGE
        ? track.clientWidth
        : 1
  const before = track.scrollLeft
  track.scrollLeft += event.deltaY * unit
  if (track.scrollLeft !== before) event.preventDefault()
}

/** Preserve horizontal gestures and zoom. Consume vertical wheel input only when the track moves. */
export function bindHorizontalTrack(track: HTMLElement) {
  const updateEdges = () => {
    track.toggleAttribute("data-more-left", track.scrollLeft > 0.5)
    track.toggleAttribute(
      "data-more-right",
      track.scrollWidth - track.clientWidth - track.scrollLeft > 0.5,
    )
  }

  track.addEventListener("scroll", updateEdges)
  track.addEventListener("wheel", scrollHorizontally, { passive: false })
  return {
    updateEdges,
    disconnect() {
      track.removeEventListener("scroll", updateEdges)
      track.removeEventListener("wheel", scrollHorizontally)
    },
  }
}
