// fallow-ignore-next-line unresolved-import -- wasm-bindgen writes the module next to this entry point at package time.
import init from "./app.js"
// fallow-ignore-next-line unresolved-import -- package-wasm.py generates the integrity manifest for this exact binary.
import parts from "./wasm-parts.js"

// Feed the compiler one verified chunk at a time. The editor and its workers use the same files.
async function* moduleBytes() {
  for (const { file, integrity } of parts) {
    const response = await fetch(new URL(file, import.meta.url), { integrity })
    if (!response.ok || !response.body) {
      throw new Error(`Could not load ${file} (HTTP ${response.status})`)
    }
    yield* decompress(response.body)
  }
}

async function* decompress(body) {
  const reader = body.pipeThrough(new DecompressionStream("gzip")).getReader()
  try {
    for (;;) {
      const { done, value } = await reader.read()
      if (done) return
      yield value
    }
  } finally {
    await reader.cancel()
    reader.releaseLock()
  }
}

export function start() {
  if (!parts.length) return init()
  const bytes = moduleBytes()
  const body = new ReadableStream({
    async pull(controller) {
      const { done, value } = await bytes.next()
      if (done) controller.close()
      else controller.enqueue(value)
    },
    cancel() {
      return bytes.return()
    },
  })
  return init({
    module_or_path: new Response(body, {
      headers: { "Content-Type": "application/wasm" },
    }),
  })
}
