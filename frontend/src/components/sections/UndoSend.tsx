import { ProgressCircle } from '@/components/charts/progress-circle'
import { Button } from '@/components/ui/button'
import { useTranslation } from '@/i18n'
import { type DeviceRef, DeviceIcon } from './DeviceIcon'

/** A send that already started from outside the app; a short window to take it back. */
export function UndoSend({
	device,
	what,
	secondsLeft,
	totalSeconds = 5,
	onUndo,
}: {
	device: DeviceRef
	what: string
	secondsLeft: number
	totalSeconds?: number
	onUndo?: () => void
}) {
	const { t } = useTranslation()
	return (
		<div
			role="status"
			className="flex items-center gap-3 rounded-full bg-foreground p-2 text-background shadow-lg"
		>
			<DeviceIcon
				type={device.type}
				className="size-9 rounded-full bg-background/15 text-background"
			/>
			<span className="min-w-0 flex-1 truncate text-sm">
				Sending {what} to <span className="font-semibold">{device.name}</span>
			</span>
			<ProgressCircle
				value={(secondsLeft / totalSeconds) * 100}
				size={28}
				strokeWidth={3}
				color="var(--background)"
			>
				<span
					className="text-[10px]"
					role="img"
					aria-label={t('common:sendScreen.undoSecondsLeft', {
						count: secondsLeft,
					})}
				>
					{secondsLeft}
				</span>
			</ProgressCircle>
			<Button
				size="sm"
				variant="outline"
				onClick={onUndo}
				className="rounded-full border-transparent bg-background text-foreground"
			>
				Undo
			</Button>
		</div>
	)
}
