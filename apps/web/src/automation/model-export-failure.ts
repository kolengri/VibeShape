import { LOCAL_FAILURE_MESSAGE_MAX_LENGTH } from "@vibeshape/automation-api/local-tools"
import {
  BinaryExportPreparationError,
  type ModelFormat,
  type PreparedModelFile,
} from "./binary-export-session"

type ExportDiagnostic = Readonly<{
  code: string
  message: string
  retryable: boolean
  sourceCode?: string | null | undefined
}>
type ModelExportResult =
  | Readonly<{ ok: true; format: ModelFormat; file: Uint8Array }>
  | Readonly<{ ok: false; diagnostic: ExportDiagnostic }>

/** Preserve actionable revision, rebuild and Part selection failures for both export tools. */
export function modelExportFailure(diagnostic: ExportDiagnostic) {
  // Worker messages may exceed the MCP diagnostic limit; an overlong one would fail validation.
  const message = diagnostic.message.slice(0, LOCAL_FAILURE_MESSAGE_MAX_LENGTH)
  if (diagnostic.code === "rebuild-failed" || diagnostic.sourceCode === "rebuild-failed")
    return { code: "rebuild-failed", message, retryable: false }
  if (diagnostic.code === "stale-revision" || diagnostic.sourceCode === "stale-revision")
    return { code: "stale-revision", message, retryable: true }
  if (diagnostic.sourceCode === "part-not-found")
    return { code: "part-not-found", message, retryable: false }
  return { code: "export-failed", message, retryable: diagnostic.retryable }
}

/** The prepared file for `prepare_model_export`, or the mapped failure thrown to the session. */
export function preparedModelExport(
  result: ModelExportResult,
  documentId: string,
  revision: number,
  format: ModelFormat,
): PreparedModelFile {
  if (!result.ok) {
    const failure = modelExportFailure(result.diagnostic)
    throw new BinaryExportPreparationError(failure.code, failure.message, failure.retryable)
  }
  return { ok: true, documentId, revision, format, file: result.file }
}
