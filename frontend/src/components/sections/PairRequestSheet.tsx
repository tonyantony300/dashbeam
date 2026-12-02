import { useEffect, useState } from 'react'
import { Button } from '@/components/ui/button'
import {
	Drawer,
	DrawerDescription,
	DrawerFooter,
	DrawerHeader,
	DrawerPanel,
	DrawerPopup,
	DrawerTitle,
} from '@/components/ui/drawer'
import { useTranslation } from '@/i18n'
import { shortFingerprint } from '@/lib/fingerprint'
import {
	formatDeviceTypeLabel,
	isKnownPairedEndpoint,
	respondNearbyInvite,
} from '@/lib/pairing-api'
import { IS_NEARBY_CAPABLE, IS_PAIRING_CAPABLE } from '@/lib/platform'
import { listen } from '@/lib/platform-api'
import { useNearbyVerificationStore } from '@/store/nearby-verification-store'
import {
	pairingDataHydrated,
	usePairingDataStore,
} from '@/store/pairing-data-store'
import { CodeCompare } from './CodeCompare'
import { DeviceIcon } from './DeviceIcon'

type PairRequest = {
	remote_endpoint_id: string
	sender_name: string
	device_type: string
	/** `link` when they redeemed this device's invite link (no code to compare). */
	via?: 'link'
}

/**
 * Receiver side of a nearby pair request: who wants to add you, the code to
 * compare, Accept/Decline.
 */
export function PairRequestSheet() {
	const { t } = useTranslation()
	const [request, setRequest] = useState<PairRequest | null>(null)

	// Link requests arrive without nearby discovery, so listen wherever pairing works.
	useEffect(() => {
		if (!IS_PAIRING_CAPABLE) return
		let disposed = false
		let unlisten: (() => void) | undefined
		void listen(
			'nearby-pair-request-received',
			(event: { payload: unknown }) => {
				let payload: PairRequest
				try {
					payload = JSON.parse(String(event.payload)) as PairRequest
				} catch {
					return
				}
				void (async () => {
					await pairingDataHydrated()
					if (disposed) return
					const { devices } = usePairingDataStore.getState()
					if (isKnownPairedEndpoint(devices, payload.remote_endpoint_id)) return
					setRequest(payload)
				})()
			}
		).then((stop) => {
			if (disposed) stop()
			else unlisten = stop
		})
		return () => {
			disposed = true
			unlisten?.()
		}
	}, [])

	if (!IS_PAIRING_CAPABLE) return null

	const respond = (accepted: boolean) => {
		if (!request) return
		setRequest(null)
		// Best-effort, as before: the sheet already closed.
		void respondNearbyInvite(request.remote_endpoint_id, accepted).catch(
			() => {}
		)
	}

	const byLink = request?.via === 'link'
	const name = request?.sender_name || ''
	const code = request ? shortFingerprint(request.remote_endpoint_id) : null
	const typeLabel = request ? formatDeviceTypeLabel(request.device_type) : ''

	return (
		<Drawer
			open={request != null}
			onOpenChange={(open) => {
				if (!open) respond(false)
			}}
		>
			<DrawerPopup showBar>
				<DrawerHeader>
					<DrawerTitle>{t('common:contacts.request.title')}</DrawerTitle>
				</DrawerHeader>
				<DrawerPanel className="flex flex-col gap-4">
					{request && (
						<>
							<div className="flex flex-col items-center gap-2 text-center">
								<DeviceIcon type={request.device_type} size="lg" />
								<div className="font-semibold">
									{t('common:contacts.request.wantsToAdd', { name })}
								</div>
								{typeLabel && (
									<div className="text-muted-foreground text-sm">
										{typeLabel}
									</div>
								)}
							</div>
							{byLink ? (
								<p className="text-center text-muted-foreground text-sm">
									{t('common:contacts.request.viaLink', { name })}
								</p>
							) : code ? (
								<CodeCompare
									code={code}
									hint={t('common:contacts.request.codeHint', {
										name: request.sender_name,
									})}
								/>
							) : (
								<p className="text-destructive text-sm">
									{t('common:receiver.nearbyInvite.fingerprintUnavailable')}
								</p>
							)}
						</>
					)}
				</DrawerPanel>
				<DrawerFooter className="flex-row *:flex-1 *:rounded-full">
					<Button size="lg" variant="secondary" onClick={() => respond(false)}>
						{t('common:receiver.declineInvite')}
					</Button>
					<Button size="lg" onClick={() => respond(true)}>
						{t('common:receiver.acceptInvite')}
					</Button>
				</DrawerFooter>
			</DrawerPopup>
		</Drawer>
	)
}

/**
 * Sender side: this device's code while the other side decides. Driven by the
 * nearby-verification store; closes on pairing or on their decline.
 */
export function VerificationSheet() {
	const { t } = useTranslation()
	const target = useNearbyVerificationStore((s) => s.target)
	const clear = useNearbyVerificationStore((s) => s.clear)
	const thisEndpointId = usePairingDataStore((s) => s.thisDevice?.endpoint_id)

	useEffect(() => {
		if (!IS_NEARBY_CAPABLE || !target) return
		let disposed = false
		const unlistens: (() => void)[] = []
		const register = (event: string, matches: (raw: string) => boolean) =>
			listen(event, (e: { payload: unknown }) => {
				if (matches(String(e.payload))) clear()
			}).then((stop) => {
				if (disposed) stop()
				else unlistens.push(stop)
			})
		// device-paired carries no endpoint id, so any pairing closes the sheet.
		void register('device-paired', () => true)
		void register('paired-invite-response', (raw) => {
			try {
				const id = (JSON.parse(raw) as { endpoint_id?: unknown }).endpoint_id
				return (
					typeof id === 'string' &&
					id.toLowerCase() === target.endpointId.toLowerCase()
				)
			} catch {
				return false
			}
		})
		return () => {
			disposed = true
			for (const stop of unlistens) stop()
		}
	}, [target, clear])

	if (!IS_NEARBY_CAPABLE) return null

	const code = thisEndpointId ? shortFingerprint(thisEndpointId) : null

	return (
		<Drawer
			open={target != null}
			onOpenChange={(open) => {
				if (!open) clear()
			}}
		>
			<DrawerPopup showBar>
				<DrawerHeader>
					<DrawerTitle>{t('common:contacts.verify.title')}</DrawerTitle>
					<DrawerDescription>
						{t('common:pairing.verification.description', {
							name: target?.name ?? '',
						})}
					</DrawerDescription>
				</DrawerHeader>
				<DrawerPanel>
					{code ? (
						<CodeCompare
							code={code}
							hint={t('common:contacts.verify.codeHint', {
								name: target?.name ?? '',
							})}
						/>
					) : (
						<p className="text-destructive text-sm">
							{t('common:pairing.verification.unavailable', {
								name: target?.name ?? '',
							})}
						</p>
					)}
				</DrawerPanel>
				<DrawerFooter className="*:rounded-full">
					<Button size="lg" variant="ghost" onClick={clear}>
						{t('common:pairing.verification.close')}
					</Button>
				</DrawerFooter>
			</DrawerPopup>
		</Drawer>
	)
}
