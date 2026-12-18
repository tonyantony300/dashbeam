import type { ReactNode } from 'react'
import { cn } from '@/lib/utils'

/** Page title row: title (24/600) + optional status badge + trailing actions. */
export function PageTitle({
	title,
	badge,
	actions,
	className,
}: {
	title: ReactNode
	badge?: ReactNode
	actions?: ReactNode
	className?: string
}) {
	return (
		<header className={cn('flex h-9 items-center gap-3 sm:h-10', className)}>
			<h1 className="min-w-0 truncate text-title text-foreground">{title}</h1>
			{badge}
			{actions ? (
				<div className="ms-auto flex items-center gap-2">{actions}</div>
			) : null}
		</header>
	)
}

/** Raised card with a line border (radius xl), the main card of a page. */
export function Card({
	className,
	children,
}: {
	className?: string
	children: ReactNode
}) {
	return (
		<section
			className={cn(
				'flex flex-col gap-3 rounded-xl border border-line bg-raised px-4 pt-3 pb-4 shadow-card',
				className
			)}
		>
			{children}
		</section>
	)
}
