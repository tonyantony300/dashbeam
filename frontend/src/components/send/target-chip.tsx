import { Check } from '@gravity-ui/icons'
import { Icon, type GravityIcon } from '@/components/ds/icon'
import { cn } from '@/lib/utils'

/** Compact recipient picker chip (mobile Send). Selected = foreground outline + check. */
export function TargetChip({
	icon,
	label,
	online,
	selected,
	disabled,
	onClick,
}: {
	icon: GravityIcon
	label: string
	online?: boolean
	selected?: boolean
	disabled?: boolean
	onClick?: () => void
}) {
	return (
		<button
			type="button"
			aria-pressed={selected}
			disabled={disabled}
			onClick={onClick}
			className={cn(
				'inline-flex h-10 shrink-0 cursor-pointer items-center gap-2 rounded-md border bg-raised px-3 text-label outline-none transition-colors',
				selected
					? 'border-foreground ring-1 ring-foreground'
					: 'border-line hover:border-line-strong',
				disabled && 'cursor-default opacity-50'
			)}
		>
			<Icon icon={icon} className="text-foreground-secondary" />
			<span className="max-w-36 truncate">{label}</span>
			{online ? <span className="size-1.5 rounded-full bg-presence" /> : null}
			{selected ? (
				<span className="flex size-4 items-center justify-center rounded-full bg-foreground text-primary-foreground">
					<Icon icon={Check} size="xs" />
				</span>
			) : null}
		</button>
	)
}
