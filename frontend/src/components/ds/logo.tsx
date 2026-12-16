import { cn } from '@/lib/utils'

/** The DashBeam app mark (the app icon: beam rings on a dark tile). */
export function Logo({
	size = 30,
	className,
}: {
	size?: number
	className?: string
}) {
	return (
		<svg
			role="img"
			aria-label="DashBeam"
			width={size}
			height={size}
			viewBox="0 0 410 410"
			className={cn('shrink-0', className)}
		>
			<rect width="410" height="410" rx="90" fill="#17181A" />
			<circle cx="205" cy="205" r="158" fill="#173727" />
			<circle cx="205" cy="205" r="91" fill="#008445" />
			<circle cx="205" cy="205" r="25" fill="#00C660" />
		</svg>
	)
}
