import { useEffect } from 'react'
import { useKeepScreenOn } from '@/hooks/use-keep-screen-on'
import { useTranslation } from '@/i18n'
import { shortFingerprint } from '@/lib/fingerprint'
import { IS_MOBILE, IS_NEARBY_CAPABLE } from '@/lib/platform'
import { listen } from '@/lib/platform-api'
import { usePairingDataStore } from '@/store/pairing-data-store'
import { useNearbyVerificationStore } from '@/store/nearby-verification-store'
import {
	AlertDialog,
	AlertDialogContent,
	AlertDialogDescription,
	AlertDialogFooter,
	AlertDialogHeader,
	AlertDialogTitle,
	AlertDialogClose,
} from '../ui/alert-dialog'
import { Button } from '../ui/button'
import { VerificationCode } from './VerificationCode'

/** Long enough to read and accept the code; a silent peer isn't coming back. */
const VERIFICATION_HOLD_MS = 2 * 60_000

/**
 * The sender's half of first-contact verification: this device's own code —
 * the same string the receiver's dialog shows, derived independently from the
 * endpoint id with no round trip. Without this screen the comparison the
 * receiver is asked to make would be impossible.
 */
export function NearbyVerificationDialog() {
	const { t } = useTranslation()
	const target = useNearbyVerificationStore((s) => s.target)
	const clear = useNearbyVerificationStore((s) => s.clear)
	const thisEndpointId = usePairingDataStore((s) => s.thisDevice?.endpoint_id)

	useEffect(() => {
		if (!IS_NEARBY_CAPABLE || !target) return

		let disposed = false
		const unlistens: (() => void)[] = []

		const register = async (
			event: string,
			matches: (raw: string) => boolean
		) => {
			const stop = await listen(event, (e: { payload: unknown }) => {
				if (matches(String(e.payload))) clear()
			})
			if (disposed) {
				stop()
			} else {
				unlistens.push(stop)
			}
		}

		const endpointMatches = (raw: string, key: string): boolean => {
			try {
				const payload = JSON.parse(raw) as Record<string, unknown>
				const id = payload[key]
				return (
					typeof id === 'string' &&
					id.toLowerCase() === target.endpointId.toLowerCase()
				)
			} catch {
				return false
			}
		}

		void (async () => {
			// They accepted: the code did its job, get out of the way.
			//
			// Closes on ANY pairing completing — `device-paired` carries only
			// `display_name`, with no endpoint id to match on. The decline path
			// below can match, and does.
			await register('device-paired', () => true)
			// They declined: nothing left to verify.
			await register('paired-invite-response', (raw) =>
				endpointMatches(raw, 'endpoint_id')
			)
		})()

		return () => {
			disposed = true
			unlistens.forEach((stop) => {
				stop()
			})
		}
	}, [target, clear])

	// The other side can't answer a phone that locked and suspended. Capped,
	// since a peer that went offline never answers and the prompt stays up.
	useKeepScreenOn(IS_NEARBY_CAPABLE && target != null, VERIFICATION_HOLD_MS)

	if (!IS_NEARBY_CAPABLE) return null

	const code = thisEndpointId ? shortFingerprint(thisEndpointId) : null

	return (
		<AlertDialog
			open={target != null}
			onOpenChange={(open) => {
				if (!open) clear()
			}}
		>
			<AlertDialogContent>
				<AlertDialogHeader>
					<AlertDialogTitle>
						{t('common:pairing.verification.title')}
					</AlertDialogTitle>
					<AlertDialogDescription>
						{t('common:pairing.verification.description', {
							name: target?.name ?? '',
						})}
						{IS_MOBILE
							? ` ${t('common:pairing.verification.keepOpenMobile')}`
							: null}
					</AlertDialogDescription>
				</AlertDialogHeader>
				<div className="px-6 pb-4">
					<VerificationCode
						code={code}
						unavailable={t('common:pairing.verification.unavailable')}
					/>
				</div>
				<AlertDialogFooter>
					<AlertDialogClose
						render={
							<Button size="sm" variant="outline">
								{t('common:pairing.verification.close')}
							</Button>
						}
						onClick={clear}
					/>
				</AlertDialogFooter>
			</AlertDialogContent>
		</AlertDialog>
	)
}
