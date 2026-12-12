import { createHash } from "node:crypto"
import { readdirSync, readFileSync, writeFileSync } from "node:fs"
import { join } from "node:path"

function integrity(data: string | Buffer) {
  return `sha256-${createHash("sha256").update(data).digest("base64")}`
}

export function writeOfflineShell(directory: string, responseHeaders = "") {
  const template = readFileSync(join(import.meta.dirname, "../apps/web/offline-worker.js"), "utf8")
  const html = readFileSync(join(directory, "index.html"), "utf8")
  const paired = html.replace(
    "<head>",
    '<head><meta name="vibeshape-local-automation" content="1">',
  )
  const files = [
    "app.webmanifest",
    "favicon.ico",
    "favicon-32.png",
    "favicon-192.png",
    "apple-touch-icon.png",
    "brand/app-icon.png",
    ...readdirSync(join(directory, "assets"))
      .filter((name) => /\.(js|css|wasm|ttf|woff2)$/.test(name))
      .map((name) => `assets/${name}`),
    ...readdirSync(join(directory, "sources"))
      .filter((name) => /\.(txt|md|html)$/.test(name))
      .map((name) => `sources/${name}`),
  ].sort()
  const entries = [
    ["/", `${integrity(html)} ${integrity(paired)}`],
    ...files.map((file) => [`/${file}`, integrity(readFileSync(join(directory, file)))]),
  ]
  const manifest = JSON.stringify(entries)
  const version = createHash("sha256")
    .update(template)
    .update(manifest)
    .update(responseHeaders)
    .digest("hex")
  writeFileSync(
    join(directory, "offline.js"),
    `${template}\nself.startOfflineWorker("${version}", ${manifest})\n`,
  )
}
