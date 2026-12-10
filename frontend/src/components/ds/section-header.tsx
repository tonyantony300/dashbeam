import type { ReactNode } from 'react'
import { cn } from '@/lib/utils'

/** Section heading (15/600) with an inline caption and trailing actions. */
export function SectionHeader({
	title,
	meta,
	actions,
	as: Tag = 'h2',
	className,
}: {
	title: ReactNode
	meta?: ReactNode
	actions?: ReactNode
	as?: 'h2' | 'h3'
	className?: string
}) {
	return (
		<div
			className={cn(
				'flex min-h-8 items-center justify-between gap-3',
				className
			)}
		>
			<div className="flex min-w-0 items-baseline gap-2">
				<Tag className="text-heading text-foreground">{title}</Tag>
				{meta ? (
					<span className="whitespace-nowrap text-caption text-foreground-tertiary tabular-nums">
						{meta}
					</span>
				) : null}
			</div>
			{actions ? (
				<div className="flex items-center gap-1">{actions}</div>
			) : null}
		</div>
	)
}
