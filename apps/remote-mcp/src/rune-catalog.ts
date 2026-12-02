import { ErrorCode, McpError } from "@modelcontextprotocol/sdk/types.js"
import { agentSkillTool } from "@vibeshape/automation-api/agent-skills"
import { localFailureSchema } from "@vibeshape/automation-api/local-tools"
import { z } from "zod"

const jsonObject = z.record(z.string(), z.unknown())
const toolName = z
  .string()
  .regex(/^[a-z][a-z0-9_]{0,95}$/)
  .refine((value) => value !== "export_model" && value !== agentSkillTool.name)
const offset = z.number().int().min(0).max(2048)
export const RUNE_PAGE_SIZE = 24
export const runeRequestSchema = z.discriminatedUnion("kind", [
  z
    .object({
      kind: z.literal("catalog"),
      offset,
      limit: z.number().int().min(1).max(RUNE_PAGE_SIZE),
    })
    .strict(),
  z
    .object({
      kind: z.literal("call"),
      operation: z.object({ tool: toolName, input: jsonObject }).strict(),
    })
    .strict(),
])
export type RuneRequest = z.infer<typeof runeRequestSchema>
const inputSchema = z
  .object({
    type: z.literal("object"),
    properties: z.record(z.string(), z.unknown()).optional(),
    required: z.array(z.string()).optional(),
  })
  .catchall(z.unknown())
const descriptor = z
  .object({
    name: toolName,
    description: z.string().min(1).max(2048),
    inputSchema,
    readOnly: z.boolean(),
  })
  .strict()
const catalogPage = z
  .object({ tools: z.array(descriptor).max(RUNE_PAGE_SIZE), nextOffset: offset.nullable() })
  .strict()
export const runeResultSchema = z.discriminatedUnion("ok", [
  localFailureSchema,
  z
    .object({ ok: z.literal(true), value: z.unknown().refine((value) => value !== undefined) })
    .strict(),
])
export const runeResultMessageSchema = z
  .object({ type: z.literal("rune_result"), requestId: z.uuid(), result: runeResultSchema })
  .strict()
export const runeWorkSchema = z
  .object({ type: z.literal("rune_work"), requestId: z.uuid(), request: runeRequestSchema })
  .strict()

export function runeOffset(cursor: string | undefined) {
  if (cursor === undefined) return 0
  if (!/^rune:[1-9]\d{0,3}$/.test(cursor) || !offset.safeParse(Number(cursor.slice(5))).success)
    throw new McpError(ErrorCode.InvalidParams, "Invalid Rune tool catalog cursor.")
  return Number(cursor.slice(5))
}

export function validatedRuneResult(
  request: RuneRequest,
  result: z.infer<typeof runeResultSchema>,
) {
  if (request.kind !== "catalog" || !result.ok) return result
  const page = catalogPage.parse(result.value)
  if (
    page.tools.length > request.limit ||
    new Set(page.tools.map((t) => t.name)).size !== page.tools.length ||
    (page.nextOffset !== null &&
      (page.tools.length === 0 || page.nextOffset !== request.offset + page.tools.length))
  )
    throw new Error("Invalid Rune catalog page.")
  return { ok: true as const, value: page }
}

export function listRuneTools(result: unknown, from: number) {
  const receipt = runeResultSchema.parse(result)
  if (!receipt.ok) throw new McpError(ErrorCode.InternalError, receipt.diagnostic.message)
  const { tools, nextOffset } = catalogPage.parse(receipt.value)
  return {
    tools: [
      ...(from === 0 ? [agentSkillTool] : []),
      ...tools.map(({ name, description, inputSchema, readOnly }) => ({
        name,
        description,
        inputSchema,
        annotations: { readOnlyHint: readOnly },
      })),
    ],
    ...(nextOffset === null ? {} : { nextCursor: `rune:${nextOffset}` }),
  }
}

const pngPreview = z
  .object({
    image: z
      .object({
        mimeType: z.literal("image/png"),
        base64: z.string().min(4).base64(),
      })
      .passthrough(),
  })
  .passthrough()

export function runeImageResult(value: unknown) {
  const frame = pngPreview.parse(value)
  const { base64, ...image } = frame.image
  const result = { ok: true, value: { ...frame, image } }
  return {
    content: [
      { type: "text" as const, text: JSON.stringify(result) },
      { type: "image" as const, data: base64, mimeType: image.mimeType },
    ],
    structuredContent: { result },
    isError: false,
  }
}
