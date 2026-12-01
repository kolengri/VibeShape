export function withinUtf8ByteLimit(text: string, limit: number) {
  // A surrogate pair uses four UTF-8 bytes for two code units; a single unit needs at most three.
  if (text.length > limit) return false
  if (text.length * 3 <= limit) return true
  let bytes = 0
  for (const character of text) {
    const point = character.codePointAt(0) ?? 0
    bytes += point < 128 ? 1 : point < 2048 ? 2 : point < 65536 ? 3 : 4
    if (bytes > limit) return false
  }
  return true
}
