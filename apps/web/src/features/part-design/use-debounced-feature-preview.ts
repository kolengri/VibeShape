import { useLayoutEffect } from "react"

export function useDebouncedFeaturePreview<Preview>({
  onPreviewChange,
  preview,
  immediate = false,
}: Readonly<{
  onPreviewChange: (preview: Preview | null) => void
  preview: Preview | null
  immediate?: boolean
}>) {
  // Schema-parsed preview records are plain data, so this key tracks semantic candidate identity.
  const previewKey = JSON.stringify(preview)

  useLayoutEffect(() => {
    if (immediate) {
      onPreviewChange(preview)
      return
    }
    onPreviewChange(null)
    const timeout = window.setTimeout(() => {
      onPreviewChange(preview)
    }, 180)
    return () => window.clearTimeout(timeout)
  }, [onPreviewChange, previewKey, immediate])

  useLayoutEffect(() => () => onPreviewChange(null), [onPreviewChange])
}
