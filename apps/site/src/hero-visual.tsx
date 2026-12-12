import { useTranslations } from "@vibeshape/i18n"
import { Button } from "@vibeshape/ui/components/button"
import { PauseIcon, PlayIcon } from "@vibeshape/ui/components/icons"
import { type RefObject, useEffect, useRef, useState, useSyncExternalStore } from "react"

const motionQuery = "(prefers-reduced-motion: reduce)"
const getReducedMotion = () => window.matchMedia(motionQuery).matches
const getServerMotion = () => true
const subscribeToMotion = (notify: () => void) => {
  const query = window.matchMedia(motionQuery)
  query.addEventListener("change", notify)
  return () => query.removeEventListener("change", notify)
}

function useVideoVisibility(ref: RefObject<HTMLVideoElement | null>) {
  const [active, setActive] = useState(false)
  useEffect(() => {
    const video = ref.current
    if (!video) return
    let visible = false
    const update = () => setActive(visible && !document.hidden)
    const observer = new IntersectionObserver(([entry]) => {
      visible = entry?.isIntersecting ?? false
      update()
    })
    observer.observe(video)
    document.addEventListener("visibilitychange", update)
    return () => {
      observer.disconnect()
      document.removeEventListener("visibilitychange", update)
    }
  }, [ref])
  return active
}

function useHeroPlayback(phase: "intro" | "floating") {
  const videoRef = useRef<HTMLVideoElement>(null)
  const [failed, setFailed] = useState(false)
  const [paused, setPaused] = useState(false)
  const active = useVideoVisibility(videoRef) && !failed && !paused

  useEffect(() => {
    const video = videoRef.current
    if (!video) return
    let cancelled = false
    if (active) {
      void video.play().catch(() => {
        if (!cancelled) setFailed(true)
      })
    } else {
      video.pause()
    }
    return () => {
      cancelled = true
      video.pause()
    }
  }, [active, phase])

  return {
    videoRef,
    active,
    failed,
    paused,
    onError: () => setFailed(true),
    togglePause: () => setPaused(!paused),
  }
}

function PlaybackVideo({
  source,
  loopSource,
  poster,
}: {
  source: string
  loopSource: string
  poster: string
}) {
  const t = useTranslations("hero")
  const [ready, setReady] = useState(false)
  const [phase, setPhase] = useState<"intro" | "floating">("intro")
  const { videoRef, active, failed, paused, onError, togglePause } = useHeroPlayback(phase)

  if (failed) return null
  const control = paused
    ? { label: t("resume"), icon: <PlayIcon /> }
    : { label: t("pause"), icon: <PauseIcon /> }
  return (
    <>
      <video
        ref={videoRef}
        src={phase === "intro" ? source : loopSource}
        poster={poster}
        loop={phase === "floating"}
        muted
        playsInline
        preload="auto"
        aria-hidden="true"
        tabIndex={-1}
        data-phase={phase}
        data-active={active}
        data-ready={ready}
        onLoadedData={() => setReady(true)}
        onEnded={() => {
          setReady(false)
          setPhase("floating")
        }}
        onError={onError}
        className="hero-media hero-playback opacity-0 data-[ready=true]:opacity-100"
      />
      <Button
        variant="outline"
        size="icon"
        aria-label={control.label}
        onClick={togglePause}
        className="absolute bottom-1 right-1 z-10 size-11 rounded-full"
      >
        {control.icon}
      </Button>
    </>
  )
}

export function HeroVisual({
  source,
  loopSource,
  poster,
  description,
}: {
  source: string
  loopSource: string
  poster: string
  description: string
}) {
  const reducedMotion = useSyncExternalStore(subscribeToMotion, getReducedMotion, getServerMotion)
  return (
    <div className="hero-visual relative">
      <img
        src={poster}
        alt={description}
        width="960"
        height="960"
        fetchPriority="high"
        className="hero-media hero-poster"
      />
      {!reducedMotion && <PlaybackVideo source={source} loopSource={loopSource} poster={poster} />}
    </div>
  )
}
