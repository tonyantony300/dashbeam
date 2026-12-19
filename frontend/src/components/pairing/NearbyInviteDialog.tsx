import { useEffect, useRef, useState } from 'react'
import { useLocation, useNavigate } from 'react-router-dom'
import { useTranslation } from '@/i18n'
import { shortFingerprint } from '@/lib/fingerprint'
import { acceptInviteAndAcknowledge } from '@/lib/invite-acceptance'
import {
	isKnownPairedEndpoint,
	isTextInvite,
	type PairedInvitePayload,
	respondNearbyInvite,
} from '@/lib/pairing-api'
import { IS_NEARBY_CAPABLE } from '@/lib/platform'
import { listen } from '@/lib/platform-api'
import { formatFileSize } from '@/lib/utils'
import { pairedDevicesForInvite } from '@/store/pairing-data-store'
import { useReceiverActionsStore } from '@/store/receiver-actions-store'
import {
	AlertDialog,
	AlertDialogClose,
	AlertDialogContent,
	AlertDialogDescription,
	AlertDialogFooter,
	AlertDialogHeader,
	AlertDialogTitle,
} from '../ui/alert-dialog'
import { Button } from '../ui/button'
import { toastManager } from '../ui/toast'
import { InviteMessagePreview } from './InviteMessagePreview'
import { VerificationCode } from './VerificationCode'

/**
 * The receiver's prompt for an invite from a device that isn't paired yet.
 * `paired-invite-received` carries both paired and Nearby senders, so this only
 * reacts when the sender is not already known — the routine case goes to
 * `PairedInviteDialog`.
 */
export function NearbyInviteDialog() {
	const { t } = useTranslation()
	const navigate = useNavigate()
	const location = useLocation()
	const [invite, setInvite] = useState<PairedInvitePayload | null>(null)
	const inviteRef = useRef<PairedInvitePayload | null>(null)
	const acceptingTicketRef = useRef<string | null>(null)
	const acceptPairedInvite = useReceiverActionsStore(
		(s) => s.acceptPairedInvite
	)

	useEffect(() => {
		if (!IS_NEARBY_CAPABLE) return

		let disposed = false
		let unlisten: (() => void) | undefined

		const setup = async () => {
			const stop = await listen(
				'paired-invite-received',
				(event: { payload: unknown }) => {
					let payload: PairedInvitePayload
					try {
						payload = JSON.parse(String(event.payload)) as PairedInvitePayload
					} catch {
						// Ignore malformed invite payloads
						return
					}
					void (async () => {
						// Wait for `devices` to hydrate, or a paired sender's invite
						// shows here as "unverified" instead of in `PairedInviteDialog`.
						const devices = await pairedDevicesForInvite(
							payload.remote_endpoint_id
						)
						if (disposed) return
						if (isKnownPairedEndpoint(devices, payload.remote_endpoint_id)) {
							return
						}
						inviteRef.current = payload
						setInvite(payload)
					})()
				}
			)
			if (disposed) {
				stop()
			} else {
				unlisten = stop
			}
		}

		void setup()

		return () => {
			disposed = true
			unlisten?.()
		}
	}, [])

	if (!IS_NEARBY_CAPABLE) return null

	const notifyInviteResponse = (endpointId: string, accepted: boolean) => {
		void respondNearbyInvite(endpointId, accepted).catch(() => {
			// Best-effort notify; accept/decline UI already proceeded.
		})
	}

	const decline = () => {
		if (acceptingTicketRef.current !== null) return
		const current = inviteRef.current
		if (!current) return
		inviteRef.current = null
		setInvite(null)
		notifyInviteResponse(current.remote_endpoint_id, false)
	}

	const accept = async () => {
		const current = inviteRef.current
		if (!current) return
		// Never accept without a verification code (malformed endpoint id). The
		// button below is disabled for the same reason.
		if (!shortFingerprint(current.remote_endpoint_id)) return
		if (acceptingTicketRef.current !== null) return
		if (!acceptPairedInvite) {
			toastManager.add({
				title: t('common:errors.receiveFailed'),
				description: t('common:receiver.openReceiveTabHint'),
				type: 'warning',
			})
			return
		}

		const ticket = current.blob_ticket
		const endpointId = current.remote_endpoint_id
		acceptingTicketRef.current = ticket
		try {
			await acceptInviteAndAcknowledge({
				accept: (onAccepted) =>
					acceptPairedInvite(current, {
						onAccepted: () => {
							acceptingTicketRef.current = null
							onAccepted()
						},
					}),
				onAccepted: () => {
					// Only close the prompt and pair once local acceptance has
					// begun; a busy receiver leaves it open for retry.
					if (inviteRef.current?.blob_ticket !== ticket) return
					inviteRef.current = null
					setInvite(null)
					// A message opens over whatever screen is showing.
					if (!isTextInvite(current) && location.pathname !== '/') {
						navigate('/')
					}
				},
				acknowledge: () => respondNearbyInvite(endpointId, true),
			})
		} finally {
			if (acceptingTicketRef.current === ticket) {
				acceptingTicketRef.current = null
			}
		}
	}

	const fingerprint = invite
		? shortFingerprint(invite.remote_endpoint_id)
		: null
	const canAccept = invite != null && fingerprint != null
	const isText = invite != null && isTextInvite(invite)

	return (
		<AlertDialog
			open={invite != null}
			onOpenChange={(open) => {
				if (!open) decline()
			}}
		>
			<AlertDialogContent>
				<AlertDialogHeader>
					<AlertDialogTitle>
						{isText
							? t('common:receiver.message.fromNearbyTitle')
							: t('common:receiver.receiveFromNearbyTitle')}
					</AlertDialogTitle>
					<AlertDialogDescription>
						{isText
							? t('common:receiver.message.wantsToSendNearby', {
									sender: invite.sender_name,
								})
							: invite
								? invite.total_size > 0
									? t('common:receiver.receiveFromNearbyDescription', {
											sender: invite.sender_name,
											count: invite.file_count,
											size: formatFileSize(invite.total_size),
										})
									: t('common:receiver.receiveFromNearbyDescriptionNoSize', {
											sender: invite.sender_name,
											count: invite.file_count,
										})
								: ''}
					</AlertDialogDescription>
				</AlertDialogHeader>
				<div className="space-y-2 px-6 pb-4">
					{isText ? <InviteMessagePreview text={invite.text_preview} /> : null}
					<p className="text-xs font-medium text-muted-foreground">
						{t('common:receiver.nearbyInvite.unverifiedSender')}
					</p>
					{invite ? (
						<VerificationCode
							code={fingerprint}
							hint={t('common:receiver.nearbyInvite.fingerprintHint', {
								sender: invite.sender_name,
							})}
							unavailable={t(
								'common:receiver.nearbyInvite.fingerprintUnavailable'
							)}
						/>
					) : null}
				</div>
				<AlertDialogFooter>
					<AlertDialogClose
						render={
							<Button size="sm" variant="outline">
								{isText
									? t('common:receiver.message.ignore')
									: t('common:receiver.declineInvite')}
							</Button>
						}
						onClick={decline}
					/>
					<Button size="sm" disabled={!canAccept} onClick={() => void accept()}>
						{/* Accepting a Nearby invite also pairs the two devices. */}
						{isText
							? t('common:receiver.message.pairAndOpen')
							: t('common:receiver.acceptInvite')}
					</Button>
				</AlertDialogFooter>
			</AlertDialogContent>
		</AlertDialog>
	)
}
