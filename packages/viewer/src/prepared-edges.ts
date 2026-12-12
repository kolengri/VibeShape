import { BufferAttribute, BufferGeometry } from "three"
import { MeshBVH } from "three-mesh-bvh"
import type { EdgePreparationPort, EdgePreparationSource } from "./edge-preparation"
import { processEdgePreparation } from "./edge-preparation-runtime"

export type EdgePreparationMode = "edges" | "picking" | "single-preview"

/** Owns one stable geometry; overlays borrow it before and after asynchronous completion. */
export class PreparedEdges {
  readonly geometry = new BufferGeometry()
  readonly #cancel?: () => void
  #disposed = false

  constructor(
    preparation: EdgePreparationPort,
    source: EdgePreparationSource,
    surface: BufferGeometry,
    onChange: () => void,
    mode: EdgePreparationMode = "edges",
  ) {
    // No placeholder attribute: replacing an already-uploaded empty attribute would orphan its GPU buffer.
    // The containing group also includes the surface; conservative bounds preserve scene framing.
    this.geometry.boundingBox = surface.boundingBox?.clone() ?? null
    this.geometry.boundingSphere = surface.boundingSphere?.clone() ?? null
    // Tiny, non-pickable drafts can display their edges in the same frame as the surface.
    if (
      mode === "single-preview" &&
      source.indices.length <= 64 * 3 &&
      source.positions.length <= 64 * 9
    ) {
      const result = processEdgePreparation({
        version: 1,
        type: "prepareEdges",
        jobId: 1,
        preparePicking: false,
        indices: source.indices,
        positions: source.positions,
      })
      if (result.type === "edgesPrepared") {
        this.geometry.setAttribute("position", new BufferAttribute(result.positions, 3))
        return
      }
    }
    const job = preparation.prepare(this, {
      positions: source.positions,
      indices: source.indices,
      preparePicking: mode === "picking",
    })
    this.#cancel = () => {
      job.cancel()
      delete surface.boundsTree
    }
    void job.result.then(
      ({ positions, picking }) => {
        if (this.#disposed) return
        this.geometry.setAttribute("position", new BufferAttribute(positions, 3))
        if (picking) {
          const data = { version: 1, index: null, ...picking }
          surface.boundsTree = MeshBVH.deserialize(data, surface, { setIndex: false })
        }
        onChange()
      },
      () => {
        // The client reports failures. Surface rendering and picking remain available without edges.
      },
    )
  }

  dispose() {
    if (this.#disposed) return
    this.#disposed = true
    this.#cancel?.()
    this.geometry.dispose()
  }
}
