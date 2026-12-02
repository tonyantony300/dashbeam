import { getCurrentWindow } from '@/lib/platform-api'
import type React from 'react'
import { IS_MACOS, IS_TAURI } from '@/lib/platform'
import { cn } from '@/lib/utils'

interface CustomTitleBarProps {
	children?: React.ReactNode
	className?: string
}

const CustomTitleBar: React.FC<CustomTitleBarProps> = ({
	children,
	className,
}) => {
	if (!IS_TAURI) {
		return children ? <div className={className}>{children}</div> : null
	}

	return (
		<div
			className={cn(
				'h-10 text-foreground flex items-center shrink-0 border-b border-border',
				'px-4',
				IS_MACOS ? 'pl-20' : '',
				children === undefined && 'border-none',
				className
			)}
			style={{
				backgroundColor: 'var(--background)',
				backdropFilter: 'blur(10px)',
			}}
		>
			<div className="flex items-center w-full gap-3">
				<div className="flex-1 min-w-0">{children}</div>

				{!IS_MACOS && <WindowControls />}
			</div>
		</div>
	)
}

const WindowControls: React.FC = () => {
	const minimize = async () => {
		try {
			const window = await getCurrentWindow()
			await window.minimize()
		} catch (error) {
			console.error('Failed to minimize window:', error)
		}
	}

	const maximize = async () => {
		try {
			const window = await getCurrentWindow()
			await window.toggleMaximize()
		} catch (error) {
			console.error('Failed to maximize window:', error)
		}
	}

	const close = async () => {
		try {
			const window = await getCurrentWindow()
			await window.close()
		} catch (error) {
			console.error('Failed to close window:', error)
		}
	}

	return (
		<div className="flex items-center gap-2">
			<button
				type="button"
				onClick={minimize}
				className="w-3 h-3 rounded-full bg-warning hover:bg-warning/80 transition-colors"
				title="Minimize"
				aria-label="Minimize window"
			/>
			<button
				type="button"
				onClick={maximize}
				className="w-3 h-3 rounded-full bg-success hover:bg-success/80 transition-colors"
				title="Maximize"
				aria-label="Maximize window"
			/>
			<button
				type="button"
				onClick={close}
				className="w-3 h-3 rounded-full bg-destructive hover:bg-destructive/80 transition-colors"
				title="Close"
				aria-label="Close window"
			/>
		</div>
	)
}

export default CustomTitleBar
