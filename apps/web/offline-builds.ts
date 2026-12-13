import { resolve } from "node:path"
import { build } from "vite"

export default async function buildEditors() {
  const root = import.meta.dirname
  for (const id of ["A", "B"]) {
    await build({
      root,
      logLevel: "error",
      build: { outDir: resolve(root, "../../artifacts/offline", id), emptyOutDir: true },
      define: { "import.meta.env.VITE_TEST_BUILD": JSON.stringify(id) },
      plugins: [
        {
          name: "test-build-identity",
          transform(code, path) {
            if (path.endsWith("/src/mount-app.tsx"))
              return `${code}\ndocument.documentElement.dataset.build = import.meta.env.VITE_TEST_BUILD`
          },
          transformIndexHtml() {
            return [{ tag: "meta", attrs: { name: "test-build", content: id } }]
          },
        },
      ],
    })
  }
}
