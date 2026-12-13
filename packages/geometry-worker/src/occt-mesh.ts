import { type MeshExportQuality, meshExportQualitySchema } from "@vibeshape/protocol"
import type { Shape3D, ShapeMesh } from "replicad"
import type {
  gp_Trsf,
  Handle_Poly_Triangulation,
  OpenCascadeInstance,
  TopAbs_ShapeEnum,
  TopoDS_Face,
} from "replicad-opencascadejs"

const hashCodeUpperBound = 2_147_483_647

interface OcctMeshOptions {
  tolerance: number
  angularTolerance: number
  budget?: PatternMeshBudget | undefined
}

export class PatternMeshLimitError extends Error {
  constructor() {
    super(
      "Pattern display mesh exceeds the memory limit. Reduce the instance count or simplify the source body.",
    )
  }
}

// Each named mesh also occurs in the aggregate. Both are cloned for document transfer.
export class PatternMeshBudget {
  #remaining = 256 * 1024 * 1024

  reserve(nodes: number, triangles: number) {
    // Three position and three normal floats per node, three indices and one face ID per triangle.
    const bytes = 4 * (nodes * 24 + triangles * 16)
    if (bytes > this.#remaining) throw new PatternMeshLimitError()
    this.#remaining -= bytes
  }
}

interface FaceMeshTarget {
  triangles: number[]
  vertices: number[]
  normals: number[]
}

function unlinkVirtualFile(opencascade: OpenCascadeInstance, path: string) {
  try {
    opencascade.FS.unlink(path)
  } catch {
    // The writer can fail before creating the virtual file.
  }
}

function appendFaceNodes(
  triangulation: ReturnType<Handle_Poly_Triangulation["get"]>,
  transformation: gp_Trsf | null,
  target: FaceMeshTarget,
) {
  const nodeOffset = target.vertices.length / 3

  for (let index = 1, count = triangulation.NbNodes(); index <= count; index += 1) {
    const node = triangulation.Node(index)

    try {
      if (!transformation) {
        target.vertices.push(node.X(), node.Y(), node.Z())
        continue
      }
      const transformed = node.Transformed(transformation)

      try {
        target.vertices.push(transformed.X(), transformed.Y(), transformed.Z())
      } finally {
        transformed.delete()
      }
    } finally {
      node.delete()
    }
  }

  return nodeOffset
}

function appendFaceNormals(
  opencascade: OpenCascadeInstance,
  face: TopoDS_Face,
  triangulationHandle: Handle_Poly_Triangulation,
  transformation: gp_Trsf | null,
  target: FaceMeshTarget,
) {
  const triangulation = triangulationHandle.get()
  const normals = new opencascade.TColgp_Array1OfDir_2(1, triangulation.NbNodes())
  const connectivity = new opencascade.Poly_Connect_2(triangulationHandle)

  try {
    opencascade.StdPrs_ToolTriangulatedShape.Normal(face, connectivity, normals)

    for (let index = normals.Lower(), last = normals.Upper(); index <= last; index += 1) {
      const normal = normals.Value(index)

      try {
        if (!transformation) {
          target.normals.push(normal.X(), normal.Y(), normal.Z())
          continue
        }
        const transformed = normal.Transformed(transformation)

        try {
          target.normals.push(transformed.X(), transformed.Y(), transformed.Z())
        } finally {
          transformed.delete()
        }
      } finally {
        normal.delete()
      }
    }
  } finally {
    connectivity.delete()
    normals.delete()
  }
}

function appendFaceTriangles(
  opencascade: OpenCascadeInstance,
  face: TopoDS_Face,
  triangulationHandle: Handle_Poly_Triangulation,
  nodeOffset: number,
  target: FaceMeshTarget,
) {
  const triangulation = triangulationHandle.get()
  const forward = opencascade.TopAbs_Orientation.TopAbs_FORWARD
  const reverseWinding = face.Orientation_1() !== forward

  for (let index = 1, count = triangulation.NbTriangles(); index <= count; index += 1) {
    const triangle = triangulation.Triangle(index)

    try {
      let first = triangle.Value(1)
      let second = triangle.Value(2)
      const third = triangle.Value(3)

      if (reverseWinding) {
        const previousFirst = first
        first = second
        second = previousFirst
      }

      target.triangles.push(first - 1 + nodeOffset, second - 1 + nodeOffset, third - 1 + nodeOffset)
    } finally {
      triangle.delete()
    }
  }
}

function appendFaceMesh(
  opencascade: OpenCascadeInstance,
  face: TopoDS_Face,
  target: FaceMeshTarget,
  budget?: PatternMeshBudget,
) {
  const location = new opencascade.TopLoc_Location_1()
  let triangulationHandle: Handle_Poly_Triangulation | undefined
  try {
    triangulationHandle = opencascade.BRep_Tool.Triangulation(face, location, 0 as never)
    if (triangulationHandle.IsNull()) {
      return false
    }

    const triangulation = triangulationHandle.get()
    budget?.reserve(triangulation.NbNodes(), triangulation.NbTriangles())
    const transformation = location.IsIdentity() ? null : location.Transformation()

    try {
      const nodeOffset = appendFaceNodes(triangulation, transformation, target)
      appendFaceNormals(opencascade, face, triangulationHandle, transformation, target)
      appendFaceTriangles(opencascade, face, triangulationHandle, nodeOffset, target)
      return true
    } finally {
      transformation?.delete()
    }
  } finally {
    triangulationHandle?.delete()
    location.delete()
  }
}

export function meshOcctShape(
  opencascade: OpenCascadeInstance,
  shape: Shape3D,
  options: OcctMeshOptions,
): ShapeMesh {
  const mesher = new opencascade.BRepMesh_IncrementalMesh_2(
    shape.wrapped,
    options.tolerance,
    false,
    options.angularTolerance,
    false,
  )
  const faceType = opencascade.TopAbs_ShapeEnum.TopAbs_FACE as TopAbs_ShapeEnum
  const shapeType = opencascade.TopAbs_ShapeEnum.TopAbs_SHAPE as TopAbs_ShapeEnum
  const explorer = new opencascade.TopExp_Explorer_2(shape.wrapped, faceType, shapeType)
  const mesh: ShapeMesh = { triangles: [], vertices: [], normals: [], faceGroups: [] }

  try {
    while (explorer.More()) {
      const rawFace = explorer.Current()
      const face = opencascade.TopoDS.Face_1(rawFace)
      const groupStart = mesh.triangles.length

      try {
        if (appendFaceMesh(opencascade, face, mesh, options.budget)) {
          mesh.faceGroups.push({
            start: groupStart,
            count: mesh.triangles.length - groupStart,
            faceId: face.HashCode(hashCodeUpperBound),
          })
        }
      } finally {
        face.delete()
        rawFace.delete()
      }

      explorer.Next()
    }

    return mesh
  } finally {
    explorer.delete()
    mesher.delete()
  }
}

export function exportMeshedOcctStl(
  opencascade: OpenCascadeInstance,
  shape: Shape3D,
  binary: boolean,
  quality?: MeshExportQuality,
) {
  const filename = "/vibeshape-export.stl"
  const checkedQuality = quality ? meshExportQualitySchema.parse(quality) : null

  try {
    // Export cleanup clears shared face triangulations; every export must rebuild all selected faces.
    if (checkedQuality) opencascade.BRepTools.Clean(shape.wrapped, true)
    const mesher = new opencascade.BRepMesh_IncrementalMesh_2(
      shape.wrapped,
      checkedQuality?.chordTolerance ?? 0.05,
      false,
      checkedQuality?.angularTolerance ?? 0.1,
      false,
    )
    try {
      if (!mesher.IsDone()) throw new Error("OCCT failed to triangulate the STL export.")
    } finally {
      mesher.delete()
    }
    if (!opencascade.StlAPI.Write(shape.wrapped, filename, !binary)) {
      throw new Error("OCCT failed to write the STL file.")
    }

    const bytes = opencascade.FS.readFile(filename)
    const ownedBytes = new Uint8Array(bytes.byteLength)
    ownedBytes.set(bytes)
    return new Blob([ownedBytes.buffer], { type: "model/stl" })
  } finally {
    unlinkVirtualFile(opencascade, filename)
    opencascade.BRepTools.Clean(shape.wrapped, true)
  }
}

export function tessellationPayload(source: ShapeMesh) {
  const positions = Float32Array.from(source.vertices)
  const normals = Float32Array.from(source.normals)
  const indices = Uint32Array.from(source.triangles)
  const triangleFaceIds = new Uint32Array(indices.length / 3)

  for (const group of source.faceGroups) {
    const firstTriangle = group.start / 3
    const triangleCount = group.count / 3
    triangleFaceIds.fill(group.faceId, firstTriangle, firstTriangle + triangleCount)
  }

  if (positions.length !== normals.length || indices.length % 3 !== 0) {
    throw new Error("Replicad returned a malformed tessellation payload.")
  }

  return { positions, normals, indices, triangleFaceIds }
}

// Pattern compounds contain the exact same faces as their independently owned named outputs.
export function joinPatternMeshes(
  bodies: readonly { mesh: ReturnType<typeof tessellationPayload> }[],
) {
  const size = bodies.reduce((sum, { mesh }) => sum + mesh.positions.length, 0)
  const count = bodies.reduce((sum, { mesh }) => sum + mesh.indices.length, 0)
  const positions = new Float32Array(size)
  const normals = new Float32Array(size)
  const indices = new Uint32Array(count)
  const triangleFaceIds = new Uint32Array(count / 3)
  let vertex = 0,
    index = 0
  for (const { mesh } of bodies) {
    positions.set(mesh.positions, vertex)
    normals.set(mesh.normals, vertex)
    triangleFaceIds.set(mesh.triangleFaceIds, index / 3)
    for (const local of mesh.indices) indices[index++] = local + vertex / 3
    vertex += mesh.positions.length
  }
  return { positions, normals, indices, triangleFaceIds }
}
