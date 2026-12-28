import { type ComponentType, lazy, Suspense } from 'react'
import { cn } from '@/lib/utils'

// The Lottie player is large and only shown during a transfer. It is
// decorative, so failing to load must not take the transfer screen down.
const loadPulseLottie = (): Promise<{
	default: ComponentType<{ isActive: boolean }>
}> => import('./PulseLottie').catch(() => ({ default: () => null }))

const PulseLottie = lazy(loadPulseLottie)

export function prefetchPulseAnimation(): void {
	void loadPulseLottie()
}

interface PulseAnimationProps {
	isTransporting: boolean
	hasActiveConnections?: boolean
	className?: string
	size?: number
}

export function PulseAnimation({
	isTransporting,
	hasActiveConnections = false,
	className = '',
	size = 180,
}: PulseAnimationProps) {
	return (
		<div
			className={cn(className, isTransporting && 'max-sm:hidden')}
			style={{ width: size, height: size }}
		>
			<Suspense fallback={null}>
				<PulseLottie isActive={isTransporting || hasActiveConnections} />
			</Suspense>
		</div>
	)
}
