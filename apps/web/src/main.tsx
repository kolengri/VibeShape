import "./schema-runtime"

import startupMessages from "./i18n/messages/startup.en.json"

const status = document.getElementById("startup-status")
if (status) status.textContent = startupMessages.startup.loading

// Keep application schema modules behind the CSP-safe runtime configuration.
void import("./mount-app").catch((error: unknown) => {
  document.querySelector(".application-startup .activity-track")?.remove()
  if (status) status.textContent = startupMessages.startup.failed
  throw error
})
