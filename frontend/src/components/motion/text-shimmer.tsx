'use client'

import { motion, useReducedMotion } from 'motion/react'
import React, { type JSX, useMemo } from 'react'
import { cn } from '@/lib/utils'

export type TextShimmerProps = {
	children: string
	as?: React.ElementType
	className?: string
	duration?: number
	spread?: number
}

export const TextShimmer = React.memo(function TextShimmer({
	children,
	as: Component = 'p',
	className,
	duration = 2,
	spread = 2,
}: TextShimmerProps) {
	const MotionComponent = motion.create(
		Component as keyof JSX.IntrinsicElements
	)
	const reduceMotion = useReducedMotion()
	const dynamicSpread = useMemo(
		() => children.length * spread,
		[children, spread]
	)

	return (
		<MotionComponent
			animate={{ backgroundPosition: '0% center' }}
			className={cn(
				'relative inline-block bg-size-[250%_100%,auto] bg-clip-text',
				'text-transparent [--base-color:var(--muted-foreground)] [--base-gradient-color:var(--foreground)]',
				'[--bg:linear-gradient(90deg,#0000_calc(50%-var(--spread)),var(--base-gradient-color),#0000_calc(50%+var(--spread)))] [background-repeat:no-repeat,padding-box]',
				className
			)}
			initial={{ backgroundPosition: '100% center' }}
			style={
				{
					'--spread': `${dynamicSpread}px`,
					backgroundImage:
						'var(--bg), linear-gradient(var(--base-color), var(--base-color))',
				} as React.CSSProperties
			}
			transition={
				reduceMotion
					? { duration: 0 }
					: { duration, ease: 'linear', repeat: Number.POSITIVE_INFINITY }
			}
		>
			{children}
		</MotionComponent>
	)
})
