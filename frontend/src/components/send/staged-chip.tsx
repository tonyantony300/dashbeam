import { Xmark } from '@gravity-ui/icons'
import type { ReactNode } from 'react'
import { Icon } from '@/components/ds/icon'

/** Item staged in the To send card: lead icon, name, remove. */
export function StagedChip({
	lead,
	label,
	removeLabel,
	onRemove,
	onClick,
	disabled,
}: {
	lead: ReactNode
	label: string
	removeLabel: string
	onRemove?: () => void
	onClick?: () => void
	disabled?: boolean
}) {
	return (
		<span className="inline-flex h-[30px] max-w-[220px] items-center gap-1.5 rounded-sm bg-surface pr-1 pl-2 text-desc font-medium text-foreground">
			<span className="inline-flex text-foreground-secondary">{lead}</span>
			{onClick ? (
				<button
					type="button"
					onClick={onClick}
					disabled={disabled}
					className="min-w-0 cursor-pointer truncate text-left outline-none hover:underline"
				>
					{label}
				</button>
			) : (
				<span className="min-w-0 truncate">{label}</span>
			)}
			{onRemove ? (
				<button
					type="button"
					aria-label={removeLabel}
					title={removeLabel}
					disabled={disabled}
					onClick={onRemove}
					className="inline-flex size-[22px] shrink-0 cursor-pointer items-center justify-center rounded-xs text-foreground-tertiary hover:bg-line hover:text-foreground disabled:pointer-events-none"
				>
					<Icon icon={Xmark} size="xs" />
				</button>
			) : null}
		</span>
	)
}
