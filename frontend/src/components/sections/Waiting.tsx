import type { ReactNode } from 'react'
import { TextShimmer } from '@/components/motion/text-shimmer'

/** Something is pending on someone else: say who, what they must do, and for how long. */
export function Waiting({
	title,
	children,
}: {
	title: string
	children?: ReactNode
}) {
	return (
		<section
			role="status"
			className="flex flex-col items-center gap-1.5 py-4 text-center"
		>
			<TextShimmer className="font-medium text-sm">{title}</TextShimmer>
			{children && (
				<div className="max-w-xs text-muted-foreground text-sm">{children}</div>
			)}
		</section>
	)
}
