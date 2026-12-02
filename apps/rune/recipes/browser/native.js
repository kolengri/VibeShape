import variant from "@jitl/quickjs-wasmfile-release-sync"
import wasm from "./node_modules/@jitl/quickjs-wasmfile-release-sync/dist/emscripten-module.wasm" with {
  type: "file",
}
import { newVariant } from "quickjs-emscripten-core"
import { execute } from "./sandbox.js"

const max = 2 * 1024 * 1024
try {
  const chunks = []
  let length = 0
  for await (const chunk of Bun.stdin.stream()) {
    length += chunk.byteLength
    if (length > max) throw new Error("The script must be at most 2 MiB.")
    chunks.push(chunk)
  }
  const bytes = await new Blob(chunks).arrayBuffer()
  const source = new TextDecoder("utf-8", { fatal: true }).decode(bytes)
  const runtime = newVariant(variant, { wasmBinary: () => Bun.file(wasm).arrayBuffer() })
  const output = await execute(source, runtime)
  await Bun.write(Bun.stdout, `0${output}`)
} catch (error) {
  await Bun.write(Bun.stdout, `1${String(error.message || error).slice(0, 512)}`)
}
