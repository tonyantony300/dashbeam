import type { ReactNode } from 'react'
import { cn } from '@/lib/utils'
import type { Tone } from './badge'

const TONE: Record<Tone, string> = {
	neutral: 'bg-surface text-foreground',
	success: 'bg-success-soft text-success',
	info: 'bg-info-soft text-info',
	warning: 'bg-warning-soft text-warning',
	danger: 'bg-danger-soft text-danger',
}

/** Leading icon tile for rows: a device, folder or transfer direction. */
export function Tile({
	tone = 'neutral',
	presence = 'none',
	size = 'md',
	className,
	children,
}: {
	tone?: Tone
	presence?: 'none' | 'online' | 'offline'
	size?: 'md' | 'lg'
	className?: string
	children: ReactNode
}) {
	return (
		<span
			data-slot="tile"
			className={cn(
				'relative inline-flex shrink-0 items-center justify-center',
				size === 'md' ? 'size-9 rounded-md' : 'size-12 rounded-lg',
				TONE[tone],
				className
			)}
		>
			{children}
			{presence !== 'none' && (
				<span
					className={cn(
						'absolute -right-0.5 -bottom-0.5 size-2.5 rounded-full ring-2 ring-ground',
						presence === 'online' ? 'bg-presence' : 'bg-line-strong'
					)}
				/>
			)}
		</span>
	)
}
