import { CaretRightIcon, CheckIcon } from '@phosphor-icons/react'
import type { ReactNode } from 'react'
import { cn } from '@/lib/utils'

export type RowTone = 'muted' | 'success' | 'warning' | 'error'

export const toneText: Record<RowTone, string> = {
	muted: 'text-muted-foreground',
	success: 'text-success',
	warning: 'text-warning',
	error: 'text-destructive',
}

/** The list that holds ListRows; the negative margin lines the icon tiles up with the heading above. */
export function ListGroup({ children }: { children: ReactNode }) {
	return <ul className="-mx-3 flex flex-col">{children}</ul>
}

/**
 * The one row for devices, recipients, history and settings: icon tile, title and
 * subtitle, then one trailing element. A row with onClick is a single button; a
 * `trailing` control sits beside that button, never inside it.
 */
export function ListRow({
	icon,
	title,
	subtitle,
	tone = 'muted',
	children,
	meta,
	trailing,
	check,
	onClick,
	label,
	wrap,
}: {
	icon?: ReactNode
	title: ReactNode
	subtitle?: ReactNode
	tone?: RowTone
	/** Extra content under the subtitle, such as a progress bar. */
	children?: ReactNode
	/** Static text or status at the end of the row, inside the button. */
	meta?: ReactNode
	/** An interactive control (switch, button) beside the row, outside the button. */
	trailing?: ReactNode
	/** Multi-select: draws a tick box inside the button and sets aria-pressed. */
	check?: boolean
	onClick?: () => void
	/** Accessible name for a clickable row; defaults to its text. */
	label?: string
	/** Let the subtitle wrap instead of truncating (for sentences, as in settings). */
	wrap?: boolean
}) {
	// A button may only hold phrasing content, so the text block is a div only when static.
	const Text = onClick ? 'span' : 'div'
	const body = (
		<>
			{icon}
			<Text className="block min-w-0 flex-1">
				<span className="block truncate font-medium text-sm">{title}</span>
				{subtitle && (
					<span
						className={cn('block text-xs', !wrap && 'truncate', toneText[tone])}
					>
						{subtitle}
					</span>
				)}
				{children}
			</Text>
			{meta}
			{check !== undefined && (
				<span
					aria-hidden="true"
					className={cn(
						'grid size-5 shrink-0 place-items-center rounded-md border text-primary-foreground',
						check && 'border-primary bg-primary'
					)}
				>
					{check && <CheckIcon weight="bold" className="size-3.5" />}
				</span>
			)}
			{onClick && check === undefined && trailing === undefined && (
				<CaretRightIcon
					aria-hidden="true"
					className="size-4 shrink-0 text-muted-foreground"
				/>
			)}
		</>
	)
	const rowClass =
		'flex min-h-14 min-w-0 flex-1 items-center gap-3 rounded-2xl px-3 py-2 text-left'
	return (
		<li className="flex items-center">
			{onClick ? (
				<button
					type="button"
					aria-label={label}
					aria-pressed={check}
					onClick={onClick}
					className={cn(
						rowClass,
						'outline-none transition-colors hover:bg-muted focus-visible:ring-2 focus-visible:ring-ring active:bg-accent'
					)}
				>
					{body}
				</button>
			) : (
				<div className={rowClass}>{body}</div>
			)}
			{trailing && <div className="shrink-0 pe-3">{trailing}</div>}
		</li>
	)
}
