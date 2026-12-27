import {
  AmbientLight,
  Box3,
  BoxGeometry,
  BufferGeometry,
  Color,
  DirectionalLight,
  DoubleSide,
  Float32BufferAttribute,
  GridHelper,
  Group,
  InstancedMesh,
  Matrix4,
  Mesh,
  MeshBasicMaterial,
  MeshStandardMaterial,
  OrthographicCamera,
  Raycaster,
  Scene,
  TorusGeometry,
  Vector2,
  Vector3,
  WebGLRenderer,
} from "three"
import { OrbitControls } from "three/addons/controls/OrbitControls.js"
import { viewerSemanticColor } from "./viewer-semantic-color"

type Body = { vertices: number[]; triangles: number[] }
type Rotation = { rotationX: number; rotationY: number; rotationZ: number }
type Marker = { facet: number; kind: "fixed" | "loaded" | "selected" }
export type OrientationFrame = {
  rotation: Rotation
  heat: number[][] | null
  scale: number
  columns: readonly { x: number; y: number; bottom: number; top: number }[]
  columnWidthMm: number
  markers: Marker[]
}
const rad = Math.PI / 180
function bodyMesh(body: Body) {
  const geometry = new BufferGeometry()
  geometry.setAttribute("position", new Float32BufferAttribute(body.vertices, 3))
  geometry.setAttribute(
    "color",
    new Float32BufferAttribute(new Float32Array(body.vertices.length).fill(1), 3),
  )
  geometry.setIndex(body.triangles)
  geometry.computeVertexNormals()
  return new Mesh(
    geometry,
    new MeshStandardMaterial({ vertexColors: true, roughness: 0.78, side: DoubleSide }),
  )
}
function rendererFor(canvas: HTMLCanvasElement) {
  const renderer = new WebGLRenderer({ canvas, antialias: true, alpha: true })
  renderer.setPixelRatio(Math.min(2, window.devicePixelRatio))
  return renderer
}

function overlays(scene: Scene, model: Group, source: Body | undefined) {
  const supports = new InstancedMesh(
    new BoxGeometry(),
    new MeshBasicMaterial({
      color: viewerSemanticColor("--axis-z"),
      transparent: true,
      opacity: 0.55,
      depthWrite: false,
    }),
    2000,
  )
  supports.frustumCulled = false
  scene.add(supports)
  const markers = new Group()
  model.add(markers)
  function clear() {
    for (const marker of markers.children) {
      if (marker instanceof Mesh) {
        marker.geometry.dispose()
        marker.material.dispose()
      }
    }
    markers.clear()
  }
  const colors = {
    fixed: viewerSemanticColor("--axis-y"),
    loaded: viewerSemanticColor("--axis-x"),
    selected: viewerSemanticColor("--diagnostic-warning"),
  }
  function update(frame: OrientationFrame) {
    supports.count = Math.min(frame.columns.length, supports.instanceMatrix.count)
    const size = frame.columnWidthMm * 0.88
    const matrix = new Matrix4()
    for (let i = 0; i < supports.count; i++) {
      const column = frame.columns[i]
      if (!column) continue
      const { x, y, bottom, top } = column
      matrix.makeScale(size, size, top - bottom).setPosition(x, y, (bottom + top) / 2)
      supports.setMatrixAt(i, matrix)
    }
    supports.instanceMatrix.needsUpdate = true
    clear()
    if (!source) return
    for (const { facet, kind } of frame.markers) {
      const ids = source.triangles.slice(3 * facet, 3 * facet + 3)
      if (ids.length !== 3) continue
      const geometry = new BufferGeometry()
      geometry.setAttribute(
        "position",
        new Float32BufferAttribute(
          ids.flatMap((i) => source.vertices.slice(i * 3, i * 3 + 3)),
          3,
        ),
      )
      markers.add(
        new Mesh(
          geometry,
          new MeshBasicMaterial({
            color: colors[kind],
            side: DoubleSide,
            polygonOffset: true,
            polygonOffsetFactor: -1,
            polygonOffsetUnits: -2,
          }),
        ),
      )
    }
  }
  return {
    update,
    dispose() {
      clear()
      supports.dispose()
      supports.geometry.dispose()
      supports.material.dispose()
    },
  }
}

function createRings(scene: Scene, radius: number) {
  const geometry = new TorusGeometry(radius, radius * 0.012, 8, 100)
  const x = new Mesh(geometry, new MeshBasicMaterial({ color: viewerSemanticColor("--axis-x") }))
  const y = new Mesh(geometry, new MeshBasicMaterial({ color: viewerSemanticColor("--axis-y") }))
  // Enlarge the picking tubes independently of the visible strokes.
  const target = new TorusGeometry(radius, radius * 0.055, 8, 100)
  const rings = [x, y].map((ring) => {
    const hit = new Mesh(target, ring.material)
    hit.visible = false
    scene.add(hit)
    return hit
  })
  scene.add(x, y)
  return {
    rings,
    update(rotation: Rotation, z: number) {
      x.rotation.set(0, Math.PI / 2 + rotation.rotationY * rad, rotation.rotationZ * rad, "ZYX")
      y.rotation.set(-Math.PI / 2, 0, rotation.rotationZ * rad, "ZYX")
      for (const [i, ring] of [x, y].entries()) {
        ring.position.z = z
        rings[i]?.position.copy(ring.position)
        rings[i]?.quaternion.copy(ring.quaternion)
      }
    },
    dispose() {
      geometry.dispose()
      target.dispose()
      for (const ring of rings) ring.material.dispose()
    },
  }
}

type Handlers = { onRotate: (rotation: Rotation) => void; onSelect: (facet: number | null) => void }
function interactions(
  canvas: HTMLCanvasElement,
  camera: OrthographicCamera,
  controls: OrbitControls,
  bodies: ReturnType<typeof bodyMesh>[],
  rings: ReturnType<typeof createRings>["rings"],
  rotation: () => Rotation,
  handlers: Handlers,
) {
  const ray = new Raycaster()
  function pick(event: PointerEvent) {
    const bounds = canvas.getBoundingClientRect()
    ray.setFromCamera(
      new Vector2(
        (2 * (event.clientX - bounds.left)) / bounds.width - 1,
        1 - (2 * (event.clientY - bounds.top)) / bounds.height,
      ),
      camera,
    )
  }
  let drag: {
    id: number
    start: Vector2
    rotation: Rotation
    axis: "rotationX" | "rotationY" | null
    tangent: Vector2
  } | null = null
  const screen = (p: Vector3) => {
    const projected = p.project(camera)
    return new Vector2(
      (projected.x * canvas.clientWidth) / 2,
      (-projected.y * canvas.clientHeight) / 2,
    )
  }
  function down(event: PointerEvent) {
    if (event.button !== 0 || !event.isPrimary) return
    pick(event)
    const hit = ray.intersectObjects([...rings, ...bodies], false)[0]
    const ring = rings.find((item) => item === hit?.object)
    const tangent = new Vector2()
    if (ring && hit) {
      const normal = new Vector3(0, 0, 1).applyQuaternion(ring.quaternion)
      const direction = normal.cross(hit.point.clone().sub(ring.position))
      tangent
        .copy(screen(direction.add(hit.point)))
        .sub(screen(hit.point))
        .normalize()
      controls.enabled = false
      canvas.setPointerCapture(event.pointerId)
      event.stopImmediatePropagation()
    }
    drag = {
      id: event.pointerId,
      start: new Vector2(event.clientX, event.clientY),
      rotation: rotation(),
      axis: ring ? (ring === rings[0] ? "rotationX" : "rotationY") : null,
      tangent,
    }
  }
  function move(event: PointerEvent) {
    if (!drag || drag.id !== event.pointerId || !drag.axis) return
    const delta = new Vector2(event.clientX, event.clientY).sub(drag.start).dot(drag.tangent)
    const angle = drag.rotation[drag.axis] + Math.round(delta * 0.75)
    handlers.onRotate({
      ...drag.rotation,
      [drag.axis]: ((((angle + 180) % 360) + 360) % 360) - 180,
    })
  }
  function up(event: PointerEvent) {
    if (!drag || drag.id !== event.pointerId) return
    if (
      event.type === "pointerup" &&
      !drag.axis &&
      bodies.length === 1 &&
      drag.start.distanceTo(new Vector2(event.clientX, event.clientY)) < 4
    ) {
      pick(event)
      handlers.onSelect(ray.intersectObjects(bodies, false)[0]?.faceIndex ?? null)
    }
    controls.enabled = true
    drag = null
  }
  canvas.addEventListener("pointerdown", down, true)
  canvas.addEventListener("pointermove", move)
  canvas.addEventListener("pointerup", up)
  canvas.addEventListener("pointercancel", up)
  canvas.addEventListener("lostpointercapture", up)
  return () => {
    canvas.removeEventListener("pointerdown", down, true)
    canvas.removeEventListener("pointermove", move)
    canvas.removeEventListener("pointerup", up)
    canvas.removeEventListener("pointercancel", up)
    canvas.removeEventListener("lostpointercapture", up)
  }
}

function createHeatPainter(bodies: ReturnType<typeof bodyMesh>[]) {
  const base = new Color(0xd3e1ed)
  const warm = viewerSemanticColor("--diagnostic-warning")
  const hot = viewerSemanticColor("--diagnostic-error")
  const color = new Color()
  return (frame: OrientationFrame) => {
    for (const [index, body] of bodies.entries()) {
      const values = frame.heat?.[index]
      const colors = body.geometry.getAttribute("color")
      for (let i = 0; i < colors.count; i++) {
        const t = frame.scale > 0 ? Math.min(1, (values?.[i] ?? 0) / frame.scale) : 0
        if (t < 0.5) color.copy(base).lerp(warm, t * 2)
        else color.copy(warm).lerp(hot, t * 2 - 1)
        colors.setXYZ(i, color.r, color.g, color.b)
      }
      colors.needsUpdate = true
    }
  }
}

/** Display only. The print worker seats the actual export from the original document. */
export function createOrientationView(
  canvas: HTMLCanvasElement,
  meshes: Body[],
  handlers: Handlers,
) {
  const renderer = rendererFor(canvas)
  const scene = new Scene()
  const model = new Group()
  const bodies = meshes.map(bodyMesh)
  const paint = createHeatPainter(bodies)
  model.add(...bodies)
  const box = new Box3().setFromObject(model, true)
  const size = Math.max(0.01, box.getSize(new Vector3()).length())
  const camera = new OrthographicCamera(-size, size, size, -size, size / 1000, size * 20)
  camera.up.set(0, 0, 1)
  camera.position.set(size * 2, -size * 3, size * 2)
  const controls = new OrbitControls(camera, canvas)
  controls.target.set(0, 0, size * 0.28)
  controls.enablePan = false
  controls.update()
  const key = new DirectionalLight(0xffffff, 2)
  key.position.set(2, -3, 5)
  const grid = new GridHelper(
    size * 2,
    24,
    viewerSemanticColor("--axis-z"),
    viewerSemanticColor("--muted-foreground"),
  )
  grid.rotation.x = Math.PI / 2
  grid.material.transparent = true
  grid.material.opacity = 0.35
  scene.add(model, grid, key, new AmbientLight(0xffffff, 1.4))
  const overlay = overlays(scene, model, meshes[0])
  const handles = createRings(scene, size * 0.54)
  let rotation: Rotation = { rotationX: 0, rotationY: 0, rotationZ: 0 }
  const detach = interactions(
    canvas,
    camera,
    controls,
    bodies,
    handles.rings,
    () => rotation,
    handlers,
  )
  const render = () => renderer.render(scene, camera)
  controls.addEventListener("change", render)
  function resize() {
    const { clientWidth: w, clientHeight: h } = canvas
    if (!w || !h) return
    renderer.setSize(w, h, false)
    const unit = (size * 0.73) / Math.min(w, h)
    camera.left = -w * unit
    camera.right = w * unit
    camera.top = h * unit
    camera.bottom = -h * unit
    camera.updateProjectionMatrix()
    render()
  }
  const observer = new ResizeObserver(resize)
  observer.observe(canvas)
  resize()
  return {
    update(frame: OrientationFrame) {
      rotation = frame.rotation
      model.position.set(0, 0, 0)
      model.rotation.set(
        rotation.rotationX * rad,
        rotation.rotationY * rad,
        rotation.rotationZ * rad,
        "ZYX",
      )
      box.makeEmpty()
      model.updateMatrixWorld(true)
      for (const body of bodies) {
        box.expandByObject(body, true)
      }
      const center = box.getCenter(new Vector3())
      model.position.set(-center.x, -center.y, -box.min.z)
      handles.update(rotation, center.z - box.min.z)
      overlay.update(frame)
      paint(frame)
      render()
    },
    dispose() {
      observer.disconnect()
      detach()
      controls.removeEventListener("change", render)
      controls.dispose()
      handles.dispose()
      overlay.dispose()
      grid.dispose()
      for (const body of bodies) {
        body.geometry.dispose()
        body.material.dispose()
      }
      renderer.dispose()
    },
  }
}
