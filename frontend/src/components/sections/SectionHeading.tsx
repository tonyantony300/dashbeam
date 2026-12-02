import type { ReactNode } from 'react'
import { cn } from '@/lib/utils'

/** The one heading for every group of content, on every screen. */
export function SectionHeading({
	children,
	action,
	id,
	level = 'section',
}: {
	children: ReactNode
	/** A small button or control at the end of the heading line. */
	action?: ReactNode
	id?: string
	/** 'sub' is a quiet label for a subgroup inside a section. */
	level?: 'section' | 'sub'
}) {
	return (
		<div className="flex min-h-7 items-center justify-between gap-2">
			<h2
				id={id}
				className={cn(
					level === 'sub'
						? 'font-medium text-muted-foreground text-xs'
						: 'font-semibold text-sm'
				)}
			>
				{children}
			</h2>
			{action}
		</div>
	)
}
