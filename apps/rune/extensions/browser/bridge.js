const key = "vibeshape-ui-plugins-v1"
const lock = "vibeshape-ui-plugins-v1"

export function readStore() {
  return localStorage.getItem(key)
}

export function writable() {
  return Boolean(navigator.locks)
}

export function writeStore(expected, next) {
  if (!navigator.locks) return Promise.reject("Web Locks are required to change installed plugins.")
  return navigator.locks.request(lock, { mode: "exclusive" }, () => {
    if (readStore() !== (expected ?? null))
      throw "The plugin store changed in another tab. Refresh and retry."
    if (next == null) localStorage.removeItem(key)
    else localStorage.setItem(key, next)
  })
}

export function watchStore(notify) {
  const receive = (event) => {
    if (event.storageArea === localStorage && (event.key === key || event.key === null)) notify()
  }
  window.addEventListener("storage", receive)
  return () => window.removeEventListener("storage", receive)
}

// Only reviewed renderer text is interpolated into this opaque document.
// Package text and numeric data arrive later through its private MessagePort.
const frameSource = `<!doctype html>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'nonce-vsui'; style-src 'nonce-vsui'; connect-src 'none'; form-action 'none'; base-uri 'none'">
<style nonce="vsui">
html{background:#24272c;color:white;font:15px system-ui}
body{margin:16px}
label,output{display:block;margin:10px 0}
input,button{font:inherit;margin:4px;padding:4px}
</style>
<body><main></main><script nonce="vsui">
const main = document.querySelector("main")
function append(tag, copy, parent = main) {
  const el = document.createElement(tag)
  el.textContent = copy
  parent.appendChild(el)
  return el
}
window.addEventListener("message", function init(event) {
  if (event.source !== parent || event.data !== "vibeshape-panel-v1" || event.ports.length !== 1) return
  window.removeEventListener("message", init)
  const port = event.ports[0]
  port.onmessage = ({ data: panel }) => {
    append("h2", panel.title)
    append("p", panel.description)
    const inputs = panel.inputs.map((spec) => {
      const row = append("label", spec.unit ? spec.label + " (" + spec.unit + ")" : spec.label)
      const input = append("input", "", row)
      input.type = "number"
      input.min = String(spec.min)
      input.max = String(spec.max)
      input.step = "any"
      input.value = String(spec.default)
      return input
    })
    append("button", "Calculate").onclick = () => port.postMessage({
      kind: "calculate", inputs: inputs.map((input) => input.valueAsNumber)
    })
    append("button", "Close").onclick = () => port.postMessage({ kind: "close" })
    const answer = append("output", "")
    answer.setAttribute("aria-live", "polite")
    port.onmessage = ({ data }) => {
      answer.textContent = typeof data.error === "string" ? data.error : data.values.map((value, i) => {
        const { label, unit } = panel.outputs[i]
        return label + " = " + Number(value.toPrecision(10)) + (unit ? " " + unit : "")
      }).join(" · ")
    }
  }
  port.postMessage({ kind: "ready" })
})
</script>`

export function openPanel(source, expected, calculate) {
  if (readStore() !== (expected ?? null))
    throw "The plugin permissions changed. Refresh and reopen its panel."
  const panel = JSON.parse(source)
  const channel = new MessageChannel()
  const frame = document.createElement("iframe")
  frame.setAttribute("sandbox", "allow-scripts")
  frame.referrerPolicy = "no-referrer"
  frame.title = panel.title
  frame.srcdoc = frameSource
  Object.assign(frame.style, {
    position: "fixed",
    zIndex: "20",
    right: "12px",
    top: "60px",
    width: "min(360px, calc(100vw - 24px))",
    height: "min(500px, calc(100vh - 72px))",
    border: "1px solid #676c74",
    borderRadius: "8px",
  })
  let ready = false
  let disposed = false
  const stop = watchStore(() => {
    try {
      if (readStore() !== (expected ?? null)) dispose()
    } catch {
      dispose()
    }
  })
  const timeout = setTimeout(dispose, 3000)
  function dispose() {
    if (disposed) return
    disposed = true
    clearTimeout(timeout)
    stop()
    channel.port1.close()
    channel.port2.close()
    frame.remove()
  }
  function calculatePanel(inputs) {
    if (readStore() !== (expected ?? null)) {
      dispose()
      return
    }
    const result = validInputs(inputs, panel.inputs.length)
      ? JSON.parse(calculate(JSON.stringify(inputs)))
      : { error: "Enter a number within each declared input range" }
    channel.port1.postMessage(result)
  }
  function initializePanel(message) {
    if (message?.kind !== "ready") {
      dispose()
      return
    }
    ready = true
    clearTimeout(timeout)
    const { title, description, inputs, outputs } = panel
    channel.port1.postMessage({
      title,
      description,
      inputs,
      outputs: outputs.map(({ label, unit }) => ({ label, unit })),
    })
  }
  function receivePanelMessage(data) {
    if (!ready) return initializePanel(data)
    if (data?.kind !== "calculate") return dispose()
    calculatePanel(data.inputs)
  }
  channel.port1.onmessage = ({ data }) => {
    if (disposed) return
    try {
      receivePanelMessage(data)
    } catch {
      dispose()
    }
  }
  frame.addEventListener(
    "load",
    () => {
      if (!disposed) frame.contentWindow.postMessage("vibeshape-panel-v1", "*", [channel.port2])
    },
    { once: true },
  )
  document.body.appendChild(frame)
  return dispose
}

function validInputs(values, expectedLength) {
  return Array.isArray(values) && values.length === expectedLength && values.every(Number.isFinite)
}
