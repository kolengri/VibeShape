import { z } from "zod"

export const navigationActions = ["orbit", "pan", "zoom"] as const
export const navigationSpeeds = [0.5, 1, 1.5, 2] as const

export const navigationPreferencesSchema = z.strictObject({
  middleDrag: z.enum(navigationActions),
  rightDrag: z.enum(navigationActions),
  orbitSpeed: z.literal(navigationSpeeds),
  panSpeed: z.literal(navigationSpeeds),
  zoomSpeed: z.literal(navigationSpeeds),
  zoomToCursor: z.boolean(),
  reverseZoom: z.boolean(),
})

export type NavigationPreferences = Readonly<z.infer<typeof navigationPreferencesSchema>>

export const defaultNavigationPreferences: NavigationPreferences = {
  middleDrag: "orbit",
  rightDrag: "pan",
  orbitSpeed: 1,
  panSpeed: 1,
  zoomSpeed: 1,
  zoomToCursor: true,
  reverseZoom: false,
}

export type SpatialNavigationMotion = Readonly<{
  horizontal: number
  vertical: number
  zoom: number
  pitch: number
  yaw: number
  roll: number
}>
