import { useEffect } from 'react'
import { IS_PAIRING_CAPABLE } from '@/lib/platform'
import { listen } from '@/lib/platform-api'
import {
	decideInvite,
	parseInvitePayload,
	parseInviteResponsePayload,
	parseJsonObject,
} from '@/lib/invite-routing'
import {
	pairingDataHydrated,
	usePairingDataStore,
} from '@/store/pairing-data-store'
import {
	buildInviteNotification,
	type NotificationKind,
} from '@/lib/invite-notification'
import { sendSystemNotification } from '@/lib/systemNotification'
import { formatFileSize } from '@/lib/utils'
import { useTranslation } from '@/i18n'

/**
 * Raises OS notifications for pairing and invite events. A separate listener
 * from the dialogs on the same events — they own interaction, this owns
 * attention — so notification changes can't break accept/decline.
 *
 * Mounted once, from `DeviceNodeSync`.
 */
export function useInviteNotifications(): void {
	const { t } = useTranslation()

	useEffect(() => {
		if (!IS_PAIRING_CAPABLE) return

		let disposed = false
		const unlistens: (() => void)[] = []

		const notify = (kind: NotificationKind, payload: unknown) => {
			const content = buildInviteNotification(kind, payload, {
				t,
				formatSize: formatFileSize,
			})
			if (!content) return
			// Best-effort: a notification failure must not touch the invite flow.
			void sendSystemNotification(content)
		}

		const register = async <T>(
			event: string,
			parse: (raw: unknown) => T | null,
			handler: (payload: T) => void
		) => {
			const stop = await listen(event, (e: { payload: unknown }) => {
				const payload = parse(e.payload)
				if (payload) handler(payload)
			})
			if (disposed) {
				stop()
			} else {
				unlistens.push(stop)
			}
		}

		const setup = async () => {
			await register(
				'nearby-pair-request-received',
				parseJsonObject,
				(payload) => {
					notify('pair-request', payload)
				}
			)

			await register(
				'paired-invite-received',
				parseInvitePayload,
				(payload) => {
					void (async () => {
						// Without this wait a paired sender's invite briefly looks
						// unpaired and gets announced as "nearby". Same guard the
						// dialog listeners use.
						await pairingDataHydrated()
						if (disposed) return
						const { devices } = usePairingDataStore.getState()
						const { notice } = decideInvite(payload, devices)
						notify(notice, payload)
					})()
				}
			)

			await register(
				'paired-invite-response',
				parseInviteResponsePayload,
				(payload) => {
					// An accept leads into a transfer that reports itself.
					if (payload.response !== 'declined') return
					notify('invite-declined', payload)
				}
			)

			await register('device-paired', parseJsonObject, (payload) => {
				notify('device-paired', payload)
			})
		}

		void setup()

		return () => {
			disposed = true
			unlistens.forEach((stop) => {
				stop()
			})
		}
	}, [t])
}
