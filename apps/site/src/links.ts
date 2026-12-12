const repositorySlug = "kolengri/VibeShape"
export const repository = `https://github.com/${repositorySlug}`
export const editorUrl = "https://cad.hello-world.cz"
export const releasesUrl = `${repository}/releases`
export const releasesApiUrl = `https://api.github.com/repos/${repositorySlug}/releases?per_page=100`
export const referenceUrl = (path: string) => `${repository}/blob/main/${path}`

export const articles = [
  { id: "getting-started", reference: "docs/product/ux-flows.md" },
  { id: "local-installation", reference: "docs/local-distribution.md" },
  { id: "parametric-modeling", reference: "docs/product/feature-matrix.md" },
  { id: "mcp", reference: "docs/mcp-quickstart.md" },
  { id: "export-and-print", reference: "docs/3d-printing.md" },
  { id: "privacy", reference: "docs/security-and-privacy.md" },
] as const
