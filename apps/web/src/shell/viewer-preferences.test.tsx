import "../../../../tests/unit/support/dom"
import { afterEach, beforeEach, describe, expect, it } from "bun:test"
import { act, cleanup, render, screen } from "@testing-library/react"
import { vi } from "../../../../tests/unit/support/bun-test"
import { createTestBrowserStorage } from "../test-support/browser-storage"
import {
  createViewerPreferencesStore,
  useViewerPreferences,
  ViewerPreferencesProvider,
} from "./viewer-preferences"

beforeEach(() => {
  vi.stubGlobal("localStorage", createTestBrowserStorage())
  localStorage.clear()
})

afterEach(() => {
  cleanup()
  localStorage.clear()
  vi.unstubAllGlobals()
})

describe("browser viewer preferences", () => {
  it("keeps safe defaults after malformed, unknown-version, oversized, or unavailable storage", () => {
    for (const raw of [
      "{",
      JSON.stringify({ version: 2, theme: "light" }),
      JSON.stringify({
        version: 1,
        theme: "invalid",
        autoHideConsumedSketches: false,
        preferredExportFormat: "step",
      }),
      "x".repeat(4097),
    ]) {
      const store = createViewerPreferencesStore({ getItem: () => raw, setItem: vi.fn() })
      expect(store.getState()).toMatchObject({
        theme: "dark",
        autoHideConsumedSketches: true,
        preferredExportFormat: "3mf",
        lastExportFormat: null,
        exportMeshQuality: "default",
        exportDestination: "file",
      })
    }
    const store = createViewerPreferencesStore({
      getItem: () => {
        throw new Error("denied")
      },
      setItem: () => {
        throw new Error("denied")
      },
    })
    store.getState().actions.setTheme("light")
    store.getState().actions.setPreferredExportFormat("stl")
    store.getState().actions.setExportMeshQuality("fine")
    store.getState().actions.setExportDestination("slicer")
    expect(store.getState()).toMatchObject({
      theme: "light",
      preferredExportFormat: "stl",
      lastExportFormat: "stl",
      exportMeshQuality: "fine",
      exportDestination: "slicer",
    })
  })

  it("persists and restores only browser preferences without authority or document data", () => {
    const navigation = {
      middleDrag: "pan",
      rightDrag: "zoom",
      orbitSpeed: 1.5,
      panSpeed: 2,
      zoomSpeed: 0.5,
      zoomToCursor: false,
      reverseZoom: true,
    } as const
    const shortcutOverrides = { "org.vibeshape.editor.shortcuts.help": { key: "j" } }
    let raw: string | null = null
    const storage = {
      getItem: () => raw,
      setItem: (_key: string, value: string) => {
        raw = value
      },
    }
    const store = createViewerPreferencesStore(storage)
    store.getState().actions.setTheme("system")
    store.getState().actions.setAutoHideConsumedSketches(false)
    store.getState().actions.setPreferredExportFormat("step")
    store.getState().actions.setExportMeshQuality("fine")
    store.getState().actions.setExportDestination("slicer")
    store.getState().actions.setNavigation(navigation)
    store.getState().actions.setShortcutOverrides(shortcutOverrides)
    expect(JSON.parse(raw ?? "null")).toEqual({
      version: 1,
      printerProfile: null,
      printBedVisible: false,
      groundGridVisible: true,
      theme: "system",
      autoHideConsumedSketches: false,
      preferredExportFormat: "step",
      lastExportFormat: "step",
      exportMeshQuality: "fine",
      exportDestination: "slicer",
      navigation,
      shortcutOverrides,
    })
    expect(createViewerPreferencesStore(storage).getState()).toMatchObject({
      theme: "system",
      autoHideConsumedSketches: false,
      preferredExportFormat: "step",
      lastExportFormat: "step",
      exportMeshQuality: "fine",
      exportDestination: "slicer",
      navigation,
      shortcutOverrides,
    })
  })

  it("defaults missing or corrupt export choices without losing older preferences", () => {
    for (const choices of [
      {},
      { lastExportFormat: "iges", exportMeshQuality: { tolerance: 1 }, exportDestination: "cloud" },
      { lastExportFormat: 1, exportMeshQuality: null, exportDestination: true },
    ]) {
      const store = createViewerPreferencesStore({
        getItem: () =>
          JSON.stringify({
            version: 1,
            theme: "light",
            autoHideConsumedSketches: false,
            preferredExportFormat: "step",
            ...choices,
          }),
        setItem: vi.fn(),
      })
      expect(store.getState()).toMatchObject({
        theme: "light",
        autoHideConsumedSketches: false,
        preferredExportFormat: "step",
        lastExportFormat: null,
        exportMeshQuality: "default",
        exportDestination: "file",
      })
    }
  })

  it("preserves existing preferences while discarding an invalid printer profile", () => {
    const storage = {
      getItem: () =>
        JSON.stringify({
          version: 1,
          theme: "light",
          autoHideConsumedSketches: false,
          preferredExportFormat: "step",
          printerProfile: { version: 1, width: -1 },
          printBedVisible: true,
        }),
      setItem: vi.fn(),
    }
    const store = createViewerPreferencesStore(storage)
    expect(store.getState()).toMatchObject({
      theme: "light",
      preferredExportFormat: "step",
      autoHideConsumedSketches: false,
      printerProfile: null,
      printBedVisible: false,
    })
  })

  it("restores a maximally sized profile name and hides the bed when its profile is removed", () => {
    const storage = createTestBrowserStorage()
    const store = createViewerPreferencesStore(storage)
    store.getState().actions.setPrinterProfile({
      version: 1,
      name: "P".repeat(128),
      bedShape: "rectangular",
      width: 220,
      depth: 220,
      height: 250,
      margin: 5,
    })
    store.getState().actions.setPrintBedVisible(true)
    expect(createViewerPreferencesStore(storage).getState().printerProfile?.name).toHaveLength(128)
    store.getState().actions.setPrinterProfile(null)
    expect(store.getState().printBedVisible).toBe(false)
  })

  it("follows system changes only in System mode and cleans up the media listener", () => {
    const media = new EventTarget() as EventTarget & {
      matches: boolean
      addListener: () => void
      removeListener: () => void
    }
    media.matches = false
    const remove = vi.spyOn(media, "removeEventListener")
    vi.stubGlobal("matchMedia", () => media)
    function Controls() {
      const actions = useViewerPreferences((state) => state.actions)
      return (
        <>
          <button type="button" onClick={() => actions.setTheme("system")}>
            System
          </button>
          <button type="button" onClick={() => actions.setTheme("light")}>
            Light
          </button>
        </>
      )
    }
    render(
      <ViewerPreferencesProvider>
        <Controls />
      </ViewerPreferencesProvider>,
    )
    expect(document.documentElement.classList.contains("dark")).toBe(true)
    act(() => screen.getByText("System").click())
    expect(document.documentElement.classList.contains("dark")).toBe(false)
    act(() => {
      media.matches = true
      media.dispatchEvent(new Event("change"))
    })
    expect(document.documentElement.classList.contains("dark")).toBe(true)
    act(() => screen.getByText("Light").click())
    expect(remove).toHaveBeenCalledWith("change", expect.any(Function))
    act(() => media.dispatchEvent(new Event("change")))
    expect(document.documentElement.style.colorScheme).toBe("light")
  })
})
