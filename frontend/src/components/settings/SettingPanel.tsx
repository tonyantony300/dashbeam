import { CaretRightIcon } from '@phosphor-icons/react'
import type { ReactNode } from 'react'
import {
	Collapsible,
	CollapsiblePanel,
	CollapsibleTrigger,
} from '@/components/ui/collapsible'

/** Muted helper text inside a setting panel. */
export function Hint({ children }: { children: ReactNode }) {
	return <p className="text-muted-foreground text-xs">{children}</p>
}

/**
 * A settings row that opens its detail inline (relay URLs, discovery config, update status).
 * Same shape as a ListRow: title, subtitle, current value, caret. Put it inside a ListGroup.
 */
export function SettingPanel({
	title,
	subtitle,
	value,
	children,
}: {
	title: ReactNode
	subtitle?: ReactNode
	/** The current choice, shown before the caret. */
	value?: ReactNode
	children: ReactNode
}) {
	return (
		<li>
			<Collapsible>
				<CollapsibleTrigger className="group/panel flex min-h-14 w-full items-center gap-3 rounded-2xl px-3 py-2 text-left outline-none transition-colors hover:bg-muted focus-visible:ring-2 focus-visible:ring-ring">
					<span className="block min-w-0 flex-1">
						<span className="block font-medium text-sm">{title}</span>
						{subtitle && (
							<span className="block text-muted-foreground text-xs">
								{subtitle}
							</span>
						)}
					</span>
					{value && (
						<span className="shrink-0 text-muted-foreground text-sm">
							{value}
						</span>
					)}
					<CaretRightIcon
						aria-hidden="true"
						className="size-4 shrink-0 text-muted-foreground transition-transform motion-reduce:transition-none group-data-panel-open/panel:rotate-90"
					/>
				</CollapsibleTrigger>
				<CollapsiblePanel>
					<div className="flex flex-col gap-4 px-3 pt-1 pb-4">{children}</div>
				</CollapsiblePanel>
			</Collapsible>
		</li>
	)
}
