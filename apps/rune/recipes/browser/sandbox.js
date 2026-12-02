import { newQuickJSWASMModuleFromVariant } from "quickjs-emscripten-core"
import { transform } from "sucrase"

const limit = 2 * 1024 * 1024
const encoder = new TextEncoder()
const setup = `
  for (const key of ["Date", "Temporal", "performance", "Atomics", "SharedArrayBuffer"])
    Object.defineProperty(globalThis, key, { value: undefined, configurable: false, writable: false });
  Math.random = () => { throw new Error("Randomness is unavailable in design scripts."); };
  Object.freeze(Math);
`

export async function execute(source, variant) {
  if (typeof source !== "string" || encoder.encode(source).length > limit)
    throw new Error("The script must be at most 2 MiB.")
  const compiled = transform(source, {
    transforms: ["typescript", "imports"],
    filePath: "design.ts",
  }).code
  const engine = await newQuickJSWASMModuleFromVariant(variant)
  const runtime = engine.newRuntime()
  try {
    runtime.setMemoryLimit(16 * 1024 * 1024)
    runtime.setMaxStackSize(512 * 1024)
    const deadline = performance.now() + 1000
    const expired = () => performance.now() >= deadline
    runtime.setInterruptHandler(expired)
    const context = runtime.newContext()
    try {
      initialize(context)
      return evaluate(context, compiled, expired)
    } finally {
      context.dispose()
    }
  } finally {
    runtime.dispose()
  }
}

function initialize(context) {
  const result = context.evalCode(setup)
  if (result.error) {
    result.error.dispose()
    throw new Error("The script sandbox could not initialize.")
  }
  result.value.dispose()
}

function evaluate(context, compiled, expired) {
  const result = context.evalCode(
    `(function() {
    "use strict";
    const serialize = JSON.stringify;
    const output = (function(exports) { ${compiled}\n; return exports.default; })(Object.create(null));
    return serialize(output);
  })()`,
    "design.ts",
  )
  if (result.error) {
    result.error.dispose()
    const detail = expired()
      ? "The script exceeded its execution deadline."
      : "Script execution failed in the isolated interpreter."
    throw new Error(detail)
  }
  try {
    return boundedJson(context, result.value)
  } finally {
    result.value.dispose()
  }
}

function boundedJson(context, value) {
  if (context.typeof(value) !== "string")
    throw new Error("The script must export JSON recipe data.")
  const output = context.getString(value)
  if (encoder.encode(output).length > limit) throw new Error("The script result exceeds 2 MiB.")
  return output
}
