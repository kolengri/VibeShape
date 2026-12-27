import { BufferAttribute, BufferGeometry, Vector3 } from "three"
import { PointsBVH } from "three-mesh-bvh"

export type OrientationStressSample = {
  readonly position: readonly [number, number, number]
  /** Symmetric model-space Cauchy stress in MPa, ordered xx, yy, zz, xy, yz, zx. */
  readonly stress: readonly [number, number, number, number, number, number]
}

/** Freeze the vertex-to-nearest-sample map once in model space, before manual rotation. */
function nearestSamples(vertices: readonly Vector3[], samples: readonly OrientationStressSample[]) {
  const positions = new Float64Array(samples.length * 3)
  for (const [i, sample] of samples.entries()) positions.set(sample.position, i * 3)
  const geometry = new BufferGeometry()
  const order = new BufferAttribute(
    Uint32Array.from(samples, (_, i) => i),
    1,
  )
  geometry.setAttribute("position", new BufferAttribute(positions, 3))
  geometry.setIndex(order)
  try {
    const tree = new PointsBVH(geometry, { verbose: false })
    const point = new Vector3()
    return vertices.map((vertex) => {
      let best = Infinity,
        index = 0
      tree.shapecast({
        boundsTraverseOrder: (box) => box.distanceToPoint(vertex),
        intersectsBounds: (_, __, distance) => (distance ?? 0) <= best,
        intersectsRange(offset, count) {
          for (let j = offset; j < offset + count; j++) {
            const id = order.getX(j)
            const distance = point.fromArray(positions, 3 * id).distanceTo(vertex)
            if (distance < best || (distance === best && id < index)) {
              best = distance
              index = id
            }
          }
          return best === 0
        },
      })
      return index
    })
  } finally {
    geometry.dispose()
  }
}

// Compression closes an interface. Only the positive normal traction n·S·n separates layers.
function tension(
  { x, y, z }: Vector3,
  [xx, yy, zz, xy, yz, zx]: OrientationStressSample["stress"],
) {
  // Keep equal principal stresses tied even when the unit vector rounds just above 1.
  const normal = xx === yy && yy === zz ? xx : x * x * xx + y * y * yy + z * z * zz
  return Math.max(0, normal + 2 * (x * y * xy + y * z * yz + z * x * zx))
}

export function stressField(
  vertices: readonly Vector3[],
  input: readonly OrientationStressSample[],
  volumeMm3: number,
) {
  const samples = input.map(({ position, stress }): OrientationStressSample => {
    if (
      position.length !== 3 ||
      stress.length !== 6 ||
      !position.every(Number.isFinite) ||
      !stress.every(Number.isFinite)
    )
      throw new Error("print-analysis.invalid-stress")
    return { position: [...position], stress: [...stress] }
  })
  const nearest = nearestSamples(vertices, samples)
  // Approximate sampling pitch from equal-volume FEM cells. Bins are comparison bands, not printer layers.
  const bandWidth = 2.5 * Math.cbrt(volumeMm3 / samples.length)
  return function measure(up: Vector3, preview: boolean) {
    const values = new Float64Array(samples.length)
    const heights = new Float64Array(samples.length)
    let peakTensionMPa = 0,
      low = Infinity,
      high = -Infinity
    for (const [
      i,
      {
        position: [x, y, z],
        stress,
      },
    ] of samples.entries()) {
      const height = x * up.x + y * up.y + z * up.z
      const value = tension(up, stress)
      values[i] = value
      heights[i] = height
      peakTensionMPa = Math.max(peakTensionMPa, value)
      low = Math.min(low, height)
      high = Math.max(high, height)
    }
    const mean = worstBandMean(heights, values, (low + high) / 2, bandWidth)
    const risk = peakTensionMPa === mean ? mean : Math.sqrt(peakTensionMPa) * Math.sqrt(mean)
    if (!Number.isFinite(risk)) throw new Error("print-analysis.invalid-stress")
    return {
      peakTensionMPa,
      risk,
      heat: preview ? [nearest.map((i) => values[i] as number)] : null,
    }
  }
}

function worstBandMean(heights: Float64Array, values: Float64Array, center: number, width: number) {
  const bands = new Map<number, { count: number; mean: number }>()
  for (const [i, height] of heights.entries()) {
    const z = (height - center) / width
    // Mirroring the build direction must reflect the same bands.
    const key = Math.sign(z) * Math.round(Math.abs(z))
    const band = bands.get(key) ?? { count: 0, mean: 0 }
    band.count++
    band.mean += ((values[i] as number) - band.mean) / band.count
    bands.set(key, band)
  }
  let worst = 0
  // A narrow rib can carry the entire tensile load even above a broad base.
  for (const { mean } of bands.values()) worst = Math.max(worst, mean)
  return worst
}
