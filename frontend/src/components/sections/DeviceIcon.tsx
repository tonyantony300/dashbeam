import {
	DesktopIcon,
	DevicesIcon,
	DeviceMobileIcon,
	DeviceTabletIcon,
	type Icon,
	LaptopIcon,
} from '@phosphor-icons/react'
import { cn } from '@/lib/utils'

/** A device as the UI names it: its device name and, when known, its type. */
export interface DeviceRef {
	name: string
	/** Backend device type: phone, laptop, desktop or tablet. */
	type?: string | null
	online?: boolean
}

const icons: Record<string, Icon> = {
	phone: DeviceMobileIcon,
	laptop: LaptopIcon,
	desktop: DesktopIcon,
	tablet: DeviceTabletIcon,
}

const sizes = {
	md: 'size-10 rounded-xl [&_svg]:size-5',
	lg: 'size-14 rounded-2xl [&_svg]:size-7',
}

/** Neutral tile with the device-type icon; a dot marks a device that is online. */
export function DeviceIcon({
	type,
	online,
	size = 'md',
	className,
}: {
	type?: string | null
	online?: boolean
	size?: keyof typeof sizes
	className?: string
}) {
	const TypeIcon = icons[(type ?? '').toLowerCase()] ?? DevicesIcon
	return (
		<span
			aria-hidden="true"
			className={cn(
				'relative grid shrink-0 place-items-center bg-muted text-foreground',
				sizes[size],
				className
			)}
		>
			<TypeIcon />
			{online && (
				<span className="absolute -right-0.5 -bottom-0.5 size-3 rounded-full bg-presence ring-2 ring-background" />
			)}
		</span>
	)
}
