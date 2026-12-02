import { Button } from '@/components/ui/button'
import { useTranslation } from '@/i18n'
import type { PairedDevice } from '@/lib/pairing-api'
import { needsConfirm, type UnfinishedSend } from '@/lib/resumable-selection'
import { getPathBaseName } from '@/lib/selection-summary'
import { DeviceIcon } from './DeviceIcon'
import { ListGroup, ListRow } from './ListRow'

/**
 * Queued sends for devices that were offline when they were picked. They go out by
 * themselves once the device is online (useOutboxRunner); after a week they wait for
 * "still send?". Files moved or deleted since queueing are flagged, not sent.
 */
export function WaitingSends({
	sends,
	devices,
	now,
	onConfirm,
	onRemove,
}: {
	sends: UnfinishedSend[]
	devices: PairedDevice[]
	now: number
	/** "Still send" or "check again": let the queued send go out. */
	onConfirm: (id: string) => void
	onRemove: (id: string) => void
}) {
	const { t } = useTranslation()
	const queued = sends.filter((s) => s.status === 'queued')
	if (!queued.length) return null

	return (
		<ListGroup>
			{queued.map((send) => {
				const device = devices.find((d) => d.endpoint_id === send.endpointId)
				const name =
					device?.display_name ??
					send.deviceName ??
					t('common:sender.unfinished.noDevice')
				const online = !!device && device.online
				const what =
					send.paths.length === 1
						? getPathBaseName(send.paths[0] ?? '')
						: t('common:sendScreen.items', { count: send.paths.length })
				const needsAnswer = !send.missing && needsConfirm(send, now)
				const status = send.missing
					? t('common:outboxScreen.missing')
					: needsAnswer
						? t('common:outboxScreen.stillSendQuestion')
						: online
							? t('common:outboxScreen.sendingSoon')
							: t('common:outboxScreen.waitingOnline')
				return (
					<ListRow
						key={send.id}
						icon={<DeviceIcon type={device?.device_type} online={online} />}
						title={t('common:sendScreen.waitingFor', { name })}
						subtitle={`${what} · ${status}`}
						trailing={
							<span className="flex gap-1">
								{(send.missing || needsAnswer) && (
									<Button
										size="sm"
										variant="ghost"
										className="rounded-full"
										onClick={() => onConfirm(send.id)}
									>
										{send.missing
											? t('common:outboxScreen.checkAgain')
											: t('common:outboxScreen.stillSend')}
									</Button>
								)}
								<Button
									size="sm"
									variant="ghost"
									className="rounded-full"
									onClick={() => onRemove(send.id)}
								>
									{t('common:sendScreen.cancel')}
								</Button>
							</span>
						}
					/>
				)
			})}
		</ListGroup>
	)
}
