import { Euler, type OrthographicCamera, Quaternion, Vector3 } from "three"
import type { NavigationPreferences, SpatialNavigationMotion } from "./navigation-preferences"

export function applySpatialCameraMotion(
  camera: OrthographicCamera,
  target: Vector3,
  motion: SpatialNavigationMotion,
  seconds: number,
  settings: NavigationPreferences,
) {
  const viewHeight = (camera.top - camera.bottom) / camera.zoom
  const pan = new Vector3(motion.horizontal, motion.vertical, 0)
    .applyQuaternion(camera.quaternion)
    .multiplyScalar(viewHeight * settings.panSpeed * seconds)
  target.add(pan)
  camera.position.add(pan)

  if (motion.pitch || motion.yaw || motion.roll) {
    const radians = 2 * settings.orbitSpeed * seconds
    const localRotation = new Quaternion().setFromEuler(
      new Euler(motion.pitch * radians, motion.yaw * radians, motion.roll * radians),
    )
    const orientation = camera.quaternion.clone()
    const worldRotation = orientation.clone().multiply(localRotation).multiply(orientation.invert())
    const offset = camera.position.clone().sub(target).applyQuaternion(worldRotation)
    camera.position.copy(target).add(offset)
    camera.up.set(0, 1, 0).applyQuaternion(camera.quaternion).applyQuaternion(worldRotation)
  }

  if (motion.zoom) {
    const direction = settings.reverseZoom ? -1 : 1
    const factor = Math.exp(motion.zoom * direction * settings.zoomSpeed * seconds * 2)
    camera.zoom = Math.max(0.0001, Math.min(10_000, camera.zoom * factor))
    camera.updateProjectionMatrix()
  }
}
