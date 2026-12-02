import variant from "@jitl/quickjs-wasmfile-release-sync"
import { execute } from "./sandbox.js"

self.addEventListener(
  "message",
  async ({ data }) => {
    try {
      self.postMessage({ output: await execute(data, variant) })
    } catch (error) {
      self.postMessage({ error: String(error.message || error).slice(0, 512) })
    }
  },
  { once: true },
)
