import { Switch as SwitchPrimitive } from "radix-ui"
import type { ComponentProps } from "react"

export function Switch(props: ComponentProps<typeof SwitchPrimitive.Root>) {
  return (
    <SwitchPrimitive.Root {...props} data-slot="switch">
      <SwitchPrimitive.Thumb data-slot="switch-thumb" />
    </SwitchPrimitive.Root>
  )
}
