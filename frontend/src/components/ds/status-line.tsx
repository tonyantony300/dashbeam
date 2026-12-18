import {
	CircleCheckFill,
	CircleExclamationFill,
	CircleInfo,
} from '@gravity-ui/icons'
import type { ReactNode } from 'react'
import { cn } from '@/lib/utils'
import { Icon, Spinner } from './icon'

const TONE = {
	neutral: 'text-foreground-secondary',
	success: 'text-success',
	info: 'text-info',
	warning: 'text-warning',
	danger: 'text-danger',
} as const

/**
 * Plain inline status line: small icon + one sentence in the status colour.
 * The replacement for tinted alert banners (DESIGN.md §1.4).
 * `checking` renders the text with a shimmer instead of a colour.
 */
export function StatusLine({
	tone = 'neutral',
	checking,
	icon,
	className,
	children,
}: {
	tone?: keyof typeof TONE
	checking?: boolean
	icon?: ReactNode
	className?: string
	children: ReactNode
}) {
	const glyph =
		icon ??
		(checking ? (
			<Spinner size="sm" className="text-foreground-tertiary" />
		) : tone === 'success' ? (
			<Icon icon={CircleCheckFill} size="sm" />
		) : tone === 'danger' || tone === 'warning' ? (
			<Icon icon={CircleExclamationFill} size="sm" />
		) : (
			<Icon icon={CircleInfo} size="sm" />
		))
	return (
		<p
			className={cn('flex items-center gap-2 text-desc', TONE[tone], className)}
		>
			{glyph}
			<span className={cn(checking && 'shimmer-text')}>{children}</span>
		</p>
	)
}
