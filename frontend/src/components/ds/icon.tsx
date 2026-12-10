import type { ComponentType, SVGProps } from 'react'
import { cn } from '@/lib/utils'

export type GravityIcon = ComponentType<SVGProps<SVGSVGElement>>

const ICON_SIZE = { xs: 12, sm: 16, md: 18, lg: 22 } as const
export type IconSize = keyof typeof ICON_SIZE

/** The one icon wrapper (DESIGN.md §3): a Gravity UI glyph in currentColor. */
export function Icon({
	icon: Glyph,
	size = 'md',
	className,
}: {
	icon: GravityIcon
	size?: IconSize
	className?: string
}) {
	const px = ICON_SIZE[size]
	return (
		<Glyph
			aria-hidden
			width={px}
			height={px}
			className={cn('shrink-0', className)}
		/>
	)
}

/** A 2px ring with an open right edge, sized like the icon it replaces. */
export function Spinner({
	size = 'md',
	className,
}: {
	size?: IconSize
	className?: string
}) {
	const px = ICON_SIZE[size]
	return (
		<span
			aria-hidden
			className={cn(
				'inline-block shrink-0 animate-spin rounded-full border-2 border-current border-r-transparent [animation-duration:.8s]',
				size === 'xs' && 'border-[1.75px]',
				className
			)}
			style={{ width: px, height: px }}
		/>
	)
}
