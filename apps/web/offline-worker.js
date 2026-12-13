// The packager appends one call with immutable, build-specific inputs.
self.startOfflineWorker = (version, files) => {
  const prefix = "vibeshape-shell-v1-"
  const name = prefix + version
  const assets = new Map(files)
  const origin = self.location.origin
  const loopback = ["localhost", "127.0.0.1", "[::1]"].includes(self.location.hostname)

  function installRequest([path, integrity]) {
    const options = { cache: "reload", integrity, credentials: "omit" }
    if (path === "/") {
      // Only a live launcher may advertise MCP. The first digest pins standalone HTML.
      options.integrity = integrity.split(" ")[0]
      if (loopback) options.headers = { "X-VibeShape-Offline": "standalone" }
    }
    return new Request(path, options)
  }

  self.addEventListener("install", (event) => {
    // addAll is atomic. A partial rollout or a quota failure cannot replace the active build.
    event.waitUntil(caches.open(name).then((cache) => cache.addAll(files.map(installRequest))))
  })

  self.addEventListener("activate", (event) => {
    // No skipWaiting. Open editors keep their worker and lazy chunks until they close.
    event.waitUntil(
      (async () => {
        for (const key of await caches.keys()) {
          if (key.startsWith(prefix) && key !== name) await caches.delete(key)
        }
        await self.clients.claim()
      })(),
    )
  })

  // The launcher can switch between standalone and paired MCP on one port. Check the
  // two valid HTML variants of this build without sending the project query.
  async function launcherDocument(cached) {
    if (!loopback) return cached
    try {
      const response = await fetch("/", {
        cache: "no-store",
        credentials: "omit",
        integrity: assets.get("/"),
        signal: AbortSignal.timeout(2500),
      })
      return response.ok ? response : cached
    } catch {
      return cached
    }
  }

  async function respond(request, path) {
    const cached = await caches.match(path, { cacheName: name })
    if (!cached) return fetch(request)
    const response = path === "/" ? await launcherDocument(cached) : cached
    // Static hosts may canonicalize index.html. Navigations reject a followed redirect.
    return response.redirected ? new Response(response.body, response) : response
  }

  const navigationAliases = new Map([
    ["/index.html", "/"],
    ["/sources/", "/sources/index.html"],
  ])

  function cachePath(request) {
    const { origin: target, pathname } = new URL(request.url)
    if (target !== origin) return null
    if (request.mode === "navigate") return navigationAliases.get(pathname) ?? pathname
    return pathname
  }

  function isShellRequest(request, path) {
    if (!assets.has(path)) return false
    return path !== "/" || request.mode === "navigate"
  }

  self.addEventListener("fetch", (event) => {
    const request = event.request
    if (request.method !== "GET" || request.headers.has("range")) return
    const path = cachePath(request)
    if (isShellRequest(request, path)) event.respondWith(respond(request, path))
  })
}
