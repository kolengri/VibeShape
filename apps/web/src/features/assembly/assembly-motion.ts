import {
  angleToRadians,
  type DocumentDisplayUnits,
  lengthToMillimeters,
  millimetersToLength,
  radiansToAngle,
} from "@vibeshape/domain"
import type { AssemblyMotionStudy, AssemblyMutation } from "@vibeshape/domain/assembly-authority"
import {
  type AssemblyJointRecord,
  assemblyJointRecordSchema,
} from "@vibeshape/domain/assembly-mates"

import { browserAuthoredUuid } from "../../document/authored-document-session"

export function studyFromSweep(
  jointId: AssemblyJointRecord["id"],
  coordinate: AssemblyMotionCoordinate["kind"],
  start: number,
  end: number,
): AssemblyMotionStudy {
  return {
    schemaVersion: 1,
    id: browserAuthoredUuid(),
    name: "Motion study",
    duration: 2,
    tracks: [
      {
        id: browserAuthoredUuid(),
        jointId,
        coordinate,
        keys: [
          { time: 0, value: start },
          { time: 2, value: end },
        ],
      },
    ],
  }
}

export type AssemblyMotionCoordinate = {
  kind: "angle" | "translation"
  value: number
  min: number
  max: number
  driven: boolean
}

export function retimeAssemblyMotionStudy(
  study: AssemblyMotionStudy,
  duration: number,
): AssemblyMotionStudy {
  if (duration === study.duration) return study
  const scale = duration / study.duration
  const scaledTime = Number.isFinite(scale)
    ? (time: number) => time * scale
    : (time: number) => (time / study.duration) * duration
  return {
    ...study,
    duration,
    tracks: study.tracks.map((track) => ({
      ...track,
      keys: track.keys.map((key) => ({
        ...key,
        time: key.time === study.duration ? duration : scaledTime(key.time),
      })),
    })),
  }
}

export function assemblyMotionCoordinates(joint: AssemblyJointRecord): AssemblyMotionCoordinate[] {
  switch (joint.kind) {
    case "fixed":
    case "ball":
      return []
    case "revolute":
    case "prismatic":
      return [
        {
          kind: joint.kind === "revolute" ? "angle" : "translation",
          value: joint.value,
          ...joint.limits,
          driven: joint.schemaVersion === 1 || joint.driven,
        },
      ]
    case "cylindrical":
      return [
        { kind: "angle", value: joint.angle, ...joint.angleLimits, driven: joint.rotationDriven },
        {
          kind: "translation",
          value: joint.translation,
          ...joint.translationLimits,
          driven: joint.translationDriven,
        },
      ]
  }
}

/** The chosen coordinate becomes a solver constraint; all other authored mate data is preserved. */
export function assemblyMotionChanges(
  joint: AssemblyJointRecord,
  coordinate: AssemblyMotionCoordinate,
  value: number,
): readonly AssemblyMutation[] {
  if (!Number.isFinite(value) || value < coordinate.min || value > coordinate.max)
    throw new Error("The motion coordinate must remain within its authored limits.")
  let updated: AssemblyJointRecord
  if (joint.kind === "revolute" || joint.kind === "prismatic") {
    if (coordinate.kind !== (joint.kind === "revolute" ? "angle" : "translation"))
      throw new Error("The selected motion coordinate does not belong to this joint.")
    updated = assemblyJointRecordSchema.parse({
      ...joint,
      value,
      ...(joint.schemaVersion === 2 ? { driven: true } : {}),
    })
  } else if (joint.kind === "cylindrical") {
    updated = assemblyJointRecordSchema.parse({
      ...joint,
      ...(coordinate.kind === "angle"
        ? { angle: value, rotationDriven: true }
        : { translation: value, translationDriven: true }),
    })
  } else throw new Error("This joint has no supported drive coordinate.")
  return [{ kind: "joint.update", joint: updated }]
}

export function assemblyMotionUnits(
  coordinate: AssemblyMotionCoordinate,
  units: DocumentDisplayUnits,
) {
  const conversion =
    coordinate.kind === "angle"
      ? {
          unit: units.angle,
          display: (value: number) => radiansToAngle(value, units.angle),
          canonical: (value: number) => angleToRadians(value, units.angle),
        }
      : {
          unit: units.length,
          display: (value: number) => millimetersToLength(value, units.length),
          canonical: (value: number) => lengthToMillimeters(value, units.length),
        }
  const display = (value: number) => Number(conversion.display(value).toPrecision(12))
  return {
    ...conversion,
    display,
    // Preserve exact authored endpoints when a displayed value makes a floating-point round trip.
    canonical: (value: number) =>
      [coordinate.value, coordinate.min, coordinate.max].find(
        (original) => display(original) === value,
      ) ?? conversion.canonical(value),
  }
}

/** One finite sweep, with exact endpoints and no implied time or collision simulation. */
export function assemblyMotionSamples(
  coordinate: AssemblyMotionCoordinate,
  start: number,
  end: number,
  count = 13,
) {
  if (
    !Number.isFinite(start) ||
    !Number.isFinite(end) ||
    Math.min(start, end) < coordinate.min ||
    Math.max(start, end) > coordinate.max ||
    start === end ||
    !Number.isInteger(count) ||
    count < 2 ||
    count > 256
  )
    throw new Error(
      "Motion requires distinct endpoints within the authored limits and 2 to 256 samples.",
    )
  return Array.from({ length: count }, (_, index) =>
    index === count - 1 ? end : start + ((end - start) * index) / (count - 1),
  )
}
