export function startRecipe(source) {
  const worker = new Worker(new URL("recipes/worker.js", document.baseURI), { type: "module" })
  let cancel
  const result = new Promise((resolve, reject) => {
    let running = true
    const finish = (complete, value) => {
      if (!running) return
      running = false
      clearTimeout(timer)
      worker.terminate()
      complete(value)
    }
    const timer = setTimeout(() => finish(reject, "The script worker timed out."), 20_000)
    cancel = () => finish(reject, "Script cancelled.")
    worker.onmessage = ({ data }) => {
      const output = data?.output
      if (typeof output === "string") {
        finish(resolve, output)
        return
      }
      finish(reject, workerError(data))
    }
    worker.onerror = () => finish(reject, "The script worker failed to load or run.")
    worker.onmessageerror = () => finish(reject, "The script worker returned an invalid message.")
    worker.postMessage(source)
  })
  return { result, cancel }
}

function workerError(data) {
  return typeof data?.error === "string" ? data.error : "Invalid script worker response."
}

export function downloadRecipeData(name, bytes) {
  const url = URL.createObjectURL(new Blob([bytes]))
  const link = document.createElement("a")
  link.href = url
  link.download = name
  link.click()
  setTimeout(() => URL.revokeObjectURL(url), 1000)
}
