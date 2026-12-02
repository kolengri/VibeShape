// fallow-ignore-next-line unresolved-import -- wasm-bindgen supplies the selected Rust entry points in each distribution.
import * as cad from "./app.js"

import { start } from "./start.js"

const ready = start()
self.onmessage = async ({ data }) => {
  try {
    await ready
    const run =
      {
        "assistant-project": cad.execute_assistant_project,
        "remote-automation": cad.execute_remote_automation,
        "scoped-archive": cad.execute_scoped_archive,
        lattice: cad.execute_lattice,
        structural: cad.execute_structural,
        picture: cad.execute_picture,
      }[self.name] ?? cad.execute_workbench
    const result = run(data, (progress) => self.postMessage({ progress }))
    self.postMessage(result, [result.buffer])
  } catch (error) {
    self.postMessage(String(error))
  }
}
