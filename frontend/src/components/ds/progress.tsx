import { cn } from '@/lib/utils'
import type { Tone } from './badge'

const BAR: Record<Tone, string> = {
	info: 'bg-info',
	success: 'bg-success',
	danger: 'bg-danger',
	warning: 'bg-warning',
	neutral: 'bg-foreground-tertiary',
}

/** Thin transfer progress bar (0–100). */
export function Progress({
	value,
	tone = 'info',
	className,
}: {
	value: number
	tone?: Tone
	className?: string
}) {
	const clamped = Math.max(0, Math.min(100, value))
	return (
		<div
			role="progressbar"
			aria-valuemin={0}
			aria-valuemax={100}
			aria-valuenow={Math.round(clamped)}
			className={cn(
				'h-1 w-full overflow-hidden rounded-full bg-surface',
				className
			)}
		>
			<div
				className={cn(
					'h-full rounded-[inherit] transition-[width] duration-300',
					BAR[tone]
				)}
				style={{ width: `${clamped}%` }}
			/>
		</div>
	)
}
