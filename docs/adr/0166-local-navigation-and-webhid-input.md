# ADR 0166: Local navigation preferences and browser WebHID input

Status: Accepted

## Context

Navigation bindings are local interaction preferences. SpaceMouse motion needs a device permission, an input format boundary, and a single viewport consumer. The browser and the packaged desktop host have different device permission policies.

## Decision

Store validated mouse settings and command ID overrides in the existing versioned viewer preference record. Apply binds to the resolved editor commands so the keyboard dispatcher and command presentation use the same descriptors. Keep lifecycle and structural gestures outside the remappable command catalog. Represent removal of a shortcut explicitly so it survives a reload. Fall back to the catalog defaults if persisted bindings collide.

Keep pointer assignments and camera transforms with the Three.js viewport. The web editor owns the hardware connection and routes bounded motion to the visible viewport under the pointer. Decode signed HID axes from supported 3Dconnexion and legacy Logitech report layouts. Ignore device button reports and discard stale motion when input stops or the device disconnects. Install a browser HID connection only after a user action selects a compatible device.

Preserve the packaged desktop host's current device permission policy. The editor exposes an unavailable state if WebHID cannot be used. No device grant, identifier, or motion is written into a project or exposed through the automation interface.

## Consequences

Projects opened on a different profile use that profile's controls. A browser reload requires a new application connection even if the browser remembers site permission. Browser automation can verify report decoding, routing, and camera response with simulated reports. Physical hardware and operating system combinations require separate validation.

See [Navigation controls](../product/navigation-controls.md) for user workflows and protocol references.
