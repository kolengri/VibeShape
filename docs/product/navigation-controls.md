# Navigation controls

Open **Application menu → Settings → Controls** to configure navigation and keyboard shortcuts. These preferences belong to the browser or desktop profile and apply across projects. Saving a project does not include them.

## Mouse and trackpad

Middle-button drag orbits by default, right-button drag pans, and the wheel zooms toward the pointer. Assign either drag button to Orbit, Pan, or Zoom. Independently adjust orbit, pan, and zoom speeds, choose whether zoom follows the pointer, and reverse zoom direction. **Reset navigation** restores the original values. Primary-button picking, the sketch navigation hold, touch gesture assignments, and view-cube gestures retain their established controls.

## Keyboard shortcuts

Choose a command and focus its **Shortcut** field to record a new binding. Use a letter, digit, or supported function key with optional modifiers. Ctrl and Command select the same primary modifier. The editor rejects an assignment if another command owns it, including commands unavailable in the current workspace. Model and sketch Undo and Redo can share bindings because each pair applies in different editing contexts.

Use **Clear shortcut** to leave the command unassigned, **Reset shortcut** to restore its default, or **Reset all shortcuts** to restore the command catalog. The command palette, shortcut help, and command surfaces show the resulting bindings. System and browser shortcuts and the editor's reserved gestures still take precedence, including Space for sketch navigation, Escape for cancellation, S for contextual commands, Ctrl/Command+K for the palette, and F2 for history or project item renaming. Sketch tools can also consume entry keys while editing a value.

## SpaceMouse

In a browser with WebHID support, choose **Connect SpaceMouse** and select a device in the browser's picker. Move the pointer over an active viewport to pan, zoom, and rotate. The camera uses the orbit, pan, and zoom speeds above. Device buttons have no assigned commands. Modal dialogs, direct sketch drawing, and a background tab pause camera input.

Use **Disconnect SpaceMouse** to end the connection. Reconnect after reloading the tab or reconnecting the hardware. The app opens the device on request for the current session. A browser can remember site permission independently.

Support targets 3Dconnexion and legacy Logitech multi-axis devices that expose either split six-byte motion reports or a combined twelve-byte motion report through WebHID. The packaged desktop permission policy disables WebHID. Use the browser editor for device input. Mouse and keyboard navigation remain available when a browser or device cannot connect.

Browser selection follows the [Chrome WebHID documentation](https://developer.chrome.com/docs/capabilities/hid). Vendor filters follow the [3Dconnexion administrator guide](https://3dconnexion.com/technical_support/3Dconnexion_Admin_Guide_v10-6-5_rev02.pdf#page=12). The multi-axis usage follows the [USB HID usage tables](https://www.usb.org/sites/default/files/hut1_5.pdf#page=33). Report decoding covers the layouts documented in the [SpaceNavigator USB capture and compatibility notes](https://github.com/AndunHH/spacemouse/blob/main/SpaceNavigator.md).
