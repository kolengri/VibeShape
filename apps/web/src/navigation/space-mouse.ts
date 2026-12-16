import type { SpatialNavigationMotion } from "@vibeshape/viewer/navigation-preferences"
import { getDesktopHost } from "../desktop/desktop-host"
import { createSpaceMouseMotion, decodeSpaceMouseReport } from "./space-mouse-reports"

type HidCollection = Readonly<{ usagePage: number; usage: number }>
type HidDevice = EventTarget & {
  vendorId: number
  opened: boolean
  collections: readonly HidCollection[]
  open: () => Promise<void>
  close: () => Promise<void>
}
type Hid = EventTarget & {
  requestDevice: (options: {
    filters: readonly (HidCollection & { vendorId: number })[]
  }) => Promise<readonly HidDevice[]>
}
type SpaceMouseStatus =
  | "idle"
  | "connecting"
  | "connected"
  | "disconnecting"
  | "failed"
  | "disconnected"

const filters = [0x256f, 0x046d].map((vendorId) => ({ vendorId, usagePage: 1, usage: 8 }))

function browserHid() {
  if (typeof window === "undefined" || getDesktopHost()) return undefined
  return (navigator as Navigator & { hid?: Hid }).hid
}

function isSpaceMouse(device: HidDevice) {
  return filters.some(
    ({ vendorId, usagePage, usage }) =>
      device.vendorId === vendorId &&
      device.collections.some(
        (collection) => collection.usagePage === usagePage && collection.usage === usage,
      ),
  )
}

async function closeDevice(device: HidDevice | undefined) {
  try {
    if (device?.opened) await device.close()
  } catch {
    // A vanished device is already detached locally.
  }
}

export function createSpaceMouseSession() {
  const change = new EventTarget()
  const motion = createSpaceMouseMotion()
  const listeners = new Set<(motion: SpatialNavigationMotion, seconds: number) => void>()
  let status: SpaceMouseStatus = "idle"
  let connection: { hid: Hid; device: HidDevice } | undefined
  let request = 0
  let frame: number | undefined
  let previousFrame: number | undefined

  function setStatus(next: SpaceMouseStatus) {
    status = next
    change.dispatchEvent(new Event("change"))
  }

  function tick(now: number) {
    frame = undefined
    const input = motion.read(now)
    if (!input || !connection) {
      previousFrame = undefined
      return
    }
    const seconds =
      previousFrame === undefined ? 1 / 60 : Math.min(0.05, (now - previousFrame) / 1000)
    previousFrame = now
    frame = requestAnimationFrame(tick)
    if (
      document.hasFocus() &&
      !document.hidden &&
      !document.querySelector('[data-slot="dialog-content"], [role="alertdialog"], [role="menu"]')
    ) {
      for (const listener of listeners) listener(input, seconds)
    }
  }

  function inputReport(event: Event) {
    const { reportId, data } = event as Event & { reportId: number; data: DataView }
    const report = decodeSpaceMouseReport(reportId, data)
    if (!report) return
    motion.update(report, performance.now())
    frame ??= requestAnimationFrame(tick)
  }

  function disconnectEvent(event: Event) {
    if ((event as Event & { device: HidDevice }).device === connection?.device) {
      void disconnect("disconnected")
    }
  }

  async function disconnect(next: SpaceMouseStatus = "idle") {
    const attempt = ++request
    const active = connection
    connection = undefined
    if (frame !== undefined) cancelAnimationFrame(frame)
    frame = undefined
    previousFrame = undefined
    motion.reset()
    active?.device.removeEventListener("inputreport", inputReport)
    active?.hid.removeEventListener("disconnect", disconnectEvent)
    if (active) {
      setStatus("disconnecting")
      await closeDevice(active.device)
    }
    if (attempt === request) setStatus(next)
  }

  async function openDevice(device: HidDevice, attempt: number) {
    if (!device.opened) await device.open()
    if (attempt === request) return true
    await closeDevice(device)
    return false
  }

  function attach(hid: Hid, device: HidDevice) {
    connection = { hid, device }
    hid.addEventListener("disconnect", disconnectEvent)
    device.addEventListener("inputreport", inputReport)
    setStatus("connected")
  }

  return {
    available: () => browserHid() !== undefined,
    status: () => status,
    subscribe(listener: () => void) {
      change.addEventListener("change", listener)
      return () => change.removeEventListener("change", listener)
    },
    subscribeMotion(listener: (motion: SpatialNavigationMotion, seconds: number) => void) {
      listeners.add(listener)
      return () => {
        listeners.delete(listener)
      }
    },
    async connect() {
      const hid = browserHid()
      if (!hid || !["idle", "failed", "disconnected"].includes(status)) return
      const attempt = ++request
      setStatus("connecting")
      let device: HidDevice | undefined
      try {
        const devices = await hid.requestDevice({ filters })
        if (attempt !== request) return
        device = devices.find(isSpaceMouse)
        if (!device) {
          setStatus(devices.length ? "failed" : "idle")
          return
        }
        if (!(await openDevice(device, attempt))) return
        attach(hid, device)
      } catch {
        await closeDevice(device)
        if (attempt === request) setStatus("failed")
      }
    },
    disconnect,
  }
}
