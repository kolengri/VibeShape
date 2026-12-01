import { describe, expect, it } from "bun:test"
import { agentSkillTool, callAgentSkillTool } from "./agent-skills"
import { localToolNameSchema, mcpToolInputJsonSchema, parseMcpToolCall } from "./local-tools"
import { toolInputDefaultFixtures } from "./tool-input-schema.test-fixtures"

describe("canonical MCP input JSON schemas", () => {
  it("serializes every registered CAD input, including canonical sketch preprocessing outputs", () => {
    for (const name of localToolNameSchema.options) {
      const schema = mcpToolInputJsonSchema(name)
      expect(schema.type).toBe("object")
      expect(JSON.stringify(schema).length).toBeGreaterThan(0)
    }
  })
  it.each(toolInputDefaultFixtures)("retains accepted omissions for $name", (fixture) => {
    expect(parseMcpToolCall(fixture.name, fixture.arguments).success).toBe(true)
  })
  it("advertises the actual defaulted pagination and no-argument skill inputs", () => {
    expect(mcpToolInputJsonSchema("list_projects").required ?? []).toEqual([])
    expect(mcpToolInputJsonSchema("model_parts").required).toEqual(["revision"])
    expect(mcpToolInputJsonSchema("read_export_chunk").required).toEqual(["exportId", "offset"])
    expect(mcpToolInputJsonSchema("model_sketch_solution").required).toEqual([
      "revision",
      "sketchId",
    ])
    expect(agentSkillTool.inputSchema.required ?? []).toEqual([])
    expect(callAgentSkillTool({}).isError).toBe(false)
  })
})

describe("explicit motion sample inputs", () => {
  const tool = "sample_assembly_motion_study"
  const id = "0195b5ac-b250-7a2c-8c33-000000000030"
  const input = { revision: 4, studyId: id, instanceIds: [id] }

  it("retains explicit times and the project guard through repeated operation parsing", () => {
    const timesSeconds = Array.from({ length: 64 }, (_, index) => index)
    expect(parseMcpToolCall(tool, { ...input, timesSeconds, projectId: id })).toMatchObject({
      success: true,
      data: { tool, projectId: id, arguments: { ...input, timesSeconds } },
    })
  })

  it("rejects invalid time lists and explicitly supplied sweep arguments", () => {
    for (const timesSeconds of [
      [],
      [0.5, 0.5],
      [1, 0.5],
      [-1],
      [3601],
      [Number.NaN],
      [Number.POSITIVE_INFINITY],
      Array.from({ length: 65 }, (_, index) => index),
    ])
      expect(parseMcpToolCall(tool, { ...input, timesSeconds }).success).toBe(false)

    for (const sweep of [{ sampleCount: 13 }, { reverse: false }, { reverse: true }])
      expect(parseMcpToolCall(tool, { ...input, timesSeconds: [0.5], ...sweep }).success).toBe(
        false,
      )
  })
})
