import type { Tool } from "@modelcontextprotocol/sdk/types.js"
import type { DecisionState } from "./contracts"

const commonTools = new Set([
  "ask_user_question",
  "read_agent_skill",
  "list_recoverable_drafts",
  "restore_draft",
  "model_info",
  "model_tree",
  "model_entity",
  "model_body_measurements",
  "create_draft",
  "preview_draft",
  "commit_draft",
  "discard_draft",
  "draft_tree",
  "draft_entity",
  "draft_body_measurements",
])

const basicModeling = /^(create|update)_(box|cylinder|sphere|cone|sketch|extrude|revolve)$/
const shapeLanguage =
  /\b(shape|geometry|body|bodies|solid|part|parts|model|visual|visually|look|silhouette|preview|reference image)\b|форм[аыуе]|геометр|корпус|тел[аоу]|детал|модел|эскиз|силуэт|референс/i
const construction =
  /\b(create|build|make|design|sculpt|edit|modify|extend|add|remove|cut|resize|repair)\b|сдела|созда|постро|спроект|смодел|добав|измен|вырез|исправ/i
const visualInspection =
  /\b(inspect|check|verify|look|compare|visualize|view|preview|shape|silhouette)\b|провер|посмотр|сравн|покаж/i
const primitives = /\b(box|cube|cylinder|sphere|sketch)\b|куб|цилиндр|сфер|параллелепипед/i
const continuation =
  /^\s*(continue|resume|go ahead|proceed|продолжай|продолжить|продолжи|дальше)[\s.!?]*$/i
const topology = /^(model|draft)_(body_topology|edges|sketch_solution)$/
const constructionFollowUp =
  /^(create|update)_(face_extent_extrude|body_revolve|body_subtract|boolean)$/
const shapeFamilies = [
  {
    cues: /fillet|chamfer|\b(edge|corner|round|bevel)|скругл|закругл|фаск|кромк/i,
    tools: /fillet|chamfer|sketch_corner/,
  },
  {
    cues: /shell|wall thickness|hollow|thicken|container|enclosure|\blid\b|оболоч|корпус|толщин|пустот|крышк/i,
    tools: /shell|thicken|loft/,
  },
  {
    cues: /hole|drill|bore|counterbore|countersink|thread|fastener|отверст|сверл|резьб|зенков/i,
    tools: /hole|thread/,
  },
  {
    cues: /sweep|coil|helix|helical|spring|loft|transition|спирал|пружин|лофт/i,
    tools: /loft|sweep|coil/,
  },
  {
    cues: /mirror|split|pattern|array|repeat|symmetr|зеркал|массив|симметр/i,
    tools: /mirror|split|pattern/,
  },
  {
    cues: /datum|plane|axis|offset|extend|press.pull|taper|scale|\bface|плоскост|смещен|масштаб|гран[иья]/i,
    tools: /datum|face_extent|face_draft|scale|press_pull|body_revolve/,
  },
  {
    cues: /combine|boolean|subtract|union|compound|intersect|cutter|cutout|объедин|вычест|пересеч/i,
    tools: /boolean|union|compound|body_subtract/,
  },
  {
    cues: /pyramid|torus|cone|primitive|mount|bracket|strut|пирамид|конус|кронштейн|креплен/i,
    tools: /pyramid|torus|cone|connect_mounts/,
  },
  {
    cues: /place|placement|align|position|transform|orient|располож|ориентир|выровн/i,
    tools: /placement/,
  },
  { cues: /text|letter|logo|emboss|engrave|надпис|текст|гравир/i, tools: /sketch_text/ },
]
const families = [
  ...shapeFamilies,
  { cues: /variable|parameter|expression|customiz/i, tools: /variable/ },
  {
    cues: /assembl|joint|motion|collision|clearance|library|kinematic|component/i,
    tools: /assembly|motion|library/,
  },
  {
    cues: /fdm|printab|print.ready|three.d.print|3d.print|overhang|orientation|lightweight|lattice|support material/i,
    tools: /fdm|print|lightweight|numerical_job/,
  },
  {
    cues: /export|backup|download|step\b|\bstl\b|3mf|gltf|\bobj\b|drawing|bom|picture|render|recipe/i,
    tools: /export|backup|picture_render/,
  },
  { cues: /import|upload|\bdxf\b|\bsvg\b|\bstep\b|\bstl\b|\bf3d\b/i, tools: /import/ },
  { cues: /texture|surface relief/i, tools: /surface_texture/ },
  {
    cues: /undo|redo|history|organiz|organis|folder|label|rename|metadata|visibil|suppress|reorder|delete/i,
    tools: /history|undo|redo|parts|folders|metadata|suppress|remove/,
  },
  {
    cues: /inspect|measure|verify|dimension|topology|volume|area|diagnos|dependenc|clearance/i,
    tools: /measure|topology|model_dependencies|diagnos|edges/,
  },
]

function userTask(text: string) {
  const marker = "\nThe following user message adds to or explicitly corrects this project task."
  const start = text.indexOf(marker)
  return text.startsWith("You are the AI assistant embedded in VibeShape,") && start !== -1
    ? text.slice(start + marker.length)
    : text
}

export function taskText(state: Pick<DecisionState, "goal" | "session">) {
  return [...(state.session?.requests ?? []), state.goal].map(userTask).join("\n")
}

export function modelingTaskTerms(request: string) {
  return shapeFamilies
    .filter(({ cues }) => cues.test(request))
    .map(({ tools }) => tools.source)
    .join(" ")
}

export function wantsShapeEvidence(state: DecisionState) {
  const task = userTask(state.goal)
  const goal = continuation.test(task) ? taskText(state) : task
  return (
    (construction.test(goal) &&
      (state.photos.length > 0 || shapeLanguage.test(goal) || primitives.test(goal))) ||
    (visualInspection.test(goal) && shapeLanguage.test(goal)) ||
    shapeFamilies.some(({ cues }) => cues.test(goal))
  )
}

export function selectTools(tools: Tool[], state: DecisionState, imageEnabled: boolean) {
  const request = taskText(state).toLowerCase()
  const last =
    state.history
      .slice()
      .reverse()
      .find(
        ({ tool }) =>
          !["model_info", "render_preview", "read_agent_skill", "ask_user_question"].includes(tool),
      )?.tool ?? ""
  const patterns = families
    .filter(({ cues, tools }) => cues.test(request) || tools.test(last))
    .map(({ tools }) => tools)
  const assemblyDraft = state.session?.activeDraft?.tool.includes("assembly")
  const modeling =
    Boolean(state.session?.activeDraft) || construction.test(request) || wantsShapeEvidence(state)
  if (modeling) patterns.push(basicModeling)
  if (modeling || /inspect|measur|topology|geometr|провер|замер/i.test(request))
    patterns.push(topology)
  if (imageEnabled) patterns.push(/^render_preview$/)
  if (assemblyDraft) patterns.push(/assembly/)
  if (basicModeling.test(last)) patterns.push(constructionFollowUp)
  return tools.filter(
    ({ name }) =>
      commonTools.has(name) ||
      request.includes(name) ||
      patterns.some((pattern) => pattern.test(name)),
  )
}
