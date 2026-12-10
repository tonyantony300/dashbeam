import { Switch as SwitchPrimitive } from '@base-ui/react/switch'
import { cn } from '@/lib/utils'

/** On/off toggle for a setting row. On uses the success colour. */
export function Switch({ className, ...props }: SwitchPrimitive.Root.Props) {
	return (
		<SwitchPrimitive.Root
			className={cn(
				'inline-flex h-6 w-10 shrink-0 cursor-pointer items-center rounded-full p-0.5 outline-none transition-colors duration-200 focus-visible:ring-2 focus-visible:ring-foreground-tertiary/40 data-checked:bg-success data-unchecked:bg-line-strong data-disabled:cursor-default data-disabled:opacity-50',
				className
			)}
			{...props}
		>
			<SwitchPrimitive.Thumb className="block size-5 rounded-full bg-white shadow-sm transition-transform duration-150 data-checked:translate-x-4" />
		</SwitchPrimitive.Root>
	)
}
