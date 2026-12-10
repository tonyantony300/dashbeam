import type { HTMLAttributes, ReactNode } from 'react'
import { cn } from '@/lib/utils'

/**
 * The one row pattern (DESIGN.md §4): lead · title over desc · trailing.
 * `trail="status"` reserves a lane so badges line up across rows.
 */
export function ListRow({
	lead,
	title,
	desc,
	below,
	trail,
	trailMode = 'auto',
	state = 'default',
	interactive = false,
	className,
	...props
}: Omit<HTMLAttributes<HTMLDivElement>, 'title'> & {
	lead?: ReactNode
	title: ReactNode
	desc?: ReactNode
	below?: ReactNode
	trail?: ReactNode
	trailMode?: 'auto' | 'status'
	state?: 'default' | 'selected' | 'dim'
	interactive?: boolean
}) {
	return (
		<div
			data-state={state}
			className={cn(
				'group/row flex min-h-14 items-center gap-3 rounded-md px-3 py-2 transition-colors duration-150',
				state === 'selected' && 'bg-surface',
				interactive && 'cursor-pointer hover:bg-surface',
				className
			)}
			{...props}
		>
			{lead ? (
				<span
					className={cn(
						'inline-flex shrink-0',
						state === 'selected' && '[&>[data-slot=tile]]:bg-raised',
						state === 'dim' && 'opacity-50'
					)}
				>
					{lead}
				</span>
			) : null}
			<div
				className={cn(
					'flex min-w-0 flex-1 flex-col gap-0.5',
					state === 'dim' && 'opacity-50'
				)}
			>
				<div
					className={cn(
						'truncate text-label text-foreground',
						state === 'selected' && 'font-semibold'
					)}
				>
					{title}
				</div>
				{desc ? (
					<div className="truncate text-desc text-foreground-secondary tabular-nums">
						{desc}
					</div>
				) : null}
				{below ? <div className="pt-1.5">{below}</div> : null}
			</div>
			{trail ? (
				<div
					className={cn(
						'flex shrink-0 items-center gap-2',
						trailMode === 'status' && 'min-w-[88px] justify-end'
					)}
				>
					{trail}
				</div>
			) : null}
		</div>
	)
}
