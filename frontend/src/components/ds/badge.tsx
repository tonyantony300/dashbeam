import { CircleCheckFill, CircleExclamationFill } from '@gravity-ui/icons'
import type { ReactNode } from 'react'
import { cn } from '@/lib/utils'
import { Icon, Spinner } from './icon'

export type Tone = 'neutral' | 'success' | 'info' | 'warning' | 'danger'

const TONE: Record<Tone, string> = {
	neutral: 'bg-surface text-foreground-secondary',
	success: 'bg-success-soft text-success',
	info: 'bg-info-soft text-info',
	warning: 'bg-warning-soft text-warning',
	danger: 'bg-danger-soft text-danger',
}

/**
 * Status pill. Colour is always paired with the word in `children`.
 * `lead`: dot, spinner (in progress), done (filled check), failed (filled !).
 */
export function Badge({
	tone = 'neutral',
	lead,
	icon,
	className,
	children,
}: {
	tone?: Tone
	lead?: 'dot' | 'spinner' | 'done' | 'failed'
	icon?: ReactNode
	className?: string
	children: ReactNode
}) {
	return (
		<span
			className={cn(
				'inline-flex h-[22px] shrink-0 items-center gap-[5px] whitespace-nowrap rounded-full px-2 text-caption leading-none tabular-nums',
				TONE[tone],
				className
			)}
		>
			{lead === 'dot' && (
				<span className="-ms-px size-1.5 rounded-full bg-current" />
			)}
			{lead === 'spinner' && <Spinner size="xs" className="-ms-0.5" />}
			{lead === 'done' && (
				<Icon icon={CircleCheckFill} size="xs" className="-ms-0.5" />
			)}
			{lead === 'failed' && (
				<Icon icon={CircleExclamationFill} size="xs" className="-ms-0.5" />
			)}
			{icon ? <span className="-ms-0.5 inline-flex">{icon}</span> : null}
			{children}
		</span>
	)
}
