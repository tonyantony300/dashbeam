import { Children, type ReactNode } from 'react'
import { cn } from '@/lib/utils'

/** A settings topic: heading + one-line desc above a bordered card of rows. */
export function SettingsGroup({
	title,
	desc,
	actions,
	children,
	className,
}: {
	title?: ReactNode
	desc?: ReactNode
	actions?: ReactNode
	children: ReactNode
	className?: string
}) {
	const rows = Children.toArray(children).filter(Boolean)
	return (
		<section className={cn('flex flex-col gap-3', className)}>
			{title || actions ? (
				<div className="flex items-end justify-between gap-4">
					<div className="flex min-w-0 flex-col gap-0.5">
						{title ? (
							<h2 className="text-heading text-foreground">{title}</h2>
						) : null}
						{desc ? (
							<p className="text-desc text-foreground-secondary">{desc}</p>
						) : null}
					</div>
					{actions ? (
						<div className="flex shrink-0 items-center gap-2">{actions}</div>
					) : null}
				</div>
			) : null}
			{rows.length > 0 && (
				<div className="divide-y divide-line overflow-hidden rounded-lg border border-line bg-raised">
					{rows}
				</div>
			)}
		</section>
	)
}

/** A row inside a SettingsGroup: title + desc on the left, a control on the right. */
export function SettingsRow({
	title,
	desc,
	lead,
	control,
	children,
	className,
}: {
	title: ReactNode
	desc?: ReactNode
	lead?: ReactNode
	control?: ReactNode
	children?: ReactNode
	className?: string
}) {
	return (
		<div className={cn('flex flex-col gap-3 px-3 py-2.5', className)}>
			<div className="flex min-h-9 items-center gap-3">
				{lead ? <span className="inline-flex shrink-0">{lead}</span> : null}
				<div className="flex min-w-0 flex-1 flex-col gap-0.5">
					<div className="text-label text-foreground">{title}</div>
					{desc ? (
						<div className="text-desc text-foreground-secondary">{desc}</div>
					) : null}
				</div>
				{control ? (
					<div className="flex shrink-0 items-center gap-2">{control}</div>
				) : null}
			</div>
			{children}
		</div>
	)
}
