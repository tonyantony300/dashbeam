import { useEffect } from 'react'
import { useLocation, useNavigate } from 'react-router-dom'
import { Button } from '@/components/ui/button'
import {
	Drawer,
	DrawerFooter,
	DrawerHeader,
	DrawerPanel,
	DrawerPopup,
	DrawerTitle,
} from '@/components/ui/drawer'
import { toastManager } from '@/components/ui/toast'
import { useTranslation } from '@/i18n'
import { contactName, respondPairedInvite } from '@/lib/pairing-api'
import { IS_PAIRING_CAPABLE } from '@/lib/platform'
import { formatReceiveSavePath } from '@/lib/receive-save-path'
import { formatFileSize } from '@/lib/utils'
import { usePairedInviteStore } from '@/store/paired-invite-store'
import { usePairingDataStore } from '@/store/pairing-data-store'
import { useReceiverActionsStore } from '@/store/receiver-actions-store'
import { DeviceIcon } from './DeviceIcon'

/** Matches the engine's PAIRED_INVITE_WAIT_SECS (30 s). */
const INVITE_WAIT_MS = 30_000

/**
 * Accept prompt for a paired, not-auto-accepted sender. Trusted senders never
 * reach it: `DeviceNodeSync` routes them to the auto-accept queue instead.
 * Accept/decline for invites from paired devices, drawn as a sheet.
 */
export function IncomingRequestSheet() {
	const { t } = useTranslation()
	const navigate = useNavigate()
	const location = useLocation()
	const invite = usePairedInviteStore((s) => s.invite)
	const dismissed = usePairedInviteStore((s) => s.dismissed)
	const setInvite = usePairedInviteStore((s) => s.setInvite)
	const setDismissed = usePairedInviteStore((s) => s.setDismissed)
	const setLastSender = usePairedInviteStore((s) => s.setLastSender)
	const acceptPairedInvite = useReceiverActionsStore(
		(s) => s.acceptPairedInvite
	)
	const savePath = useReceiverActionsStore((s) => s.savePath)
	const sender = usePairingDataStore((s) =>
		s.devices.find(
			(d) =>
				d.endpoint_id.toLowerCase() === invite?.remote_endpoint_id.toLowerCase()
		)
	)
	const senderName =
		(sender ? contactName(sender) : invite?.sender_name) ||
		t('common:incoming.unknownSender')

	const respond = async (accepted: boolean) => {
		const current = usePairedInviteStore.getState().invite
		if (!current) return
		if (accepted && !acceptPairedInvite) {
			toastManager.add({
				title: t('common:errors.receiveFailed'),
				description: t('common:receiver.openReceiveTabHint'),
				type: 'warning',
			})
			return
		}
		setInvite(null)
		void respondPairedInvite(current.remote_endpoint_id, accepted).catch(() => {
			// Best-effort notify; accept/decline UI already proceeded.
		})
		if (!accepted || !acceptPairedInvite) return
		setLastSender(senderName)
		if (location.pathname !== '/receive') navigate('/receive')
		try {
			await acceptPairedInvite(current)
		} catch {
			// The accept path surfaces its own errors.
		}
	}

	// The sender stops waiting after PAIRED_INVITE_WAIT_SECS (engine/protocol/src/pairing.rs),
	// so an unanswered offer goes stale then; drop it rather than offer a dead Accept.
	useEffect(() => {
		if (!invite) return
		const timer = setTimeout(() => {
			if (usePairedInviteStore.getState().invite === invite) setInvite(null)
		}, INVITE_WAIT_MS)
		return () => clearTimeout(timer)
	}, [invite, setInvite])

	if (!IS_PAIRING_CAPABLE) return null

	return (
		<IncomingRequestView
			open={invite != null && !dismissed}
			// Swipe, Esc and outside-tap only hide the sheet: the offer stays pending
			// (Receive lists it) until Accept or the explicit Decline.
			onOpenChange={(open) => {
				if (!open) setDismissed(true)
			}}
			senderName={senderName}
			senderType={sender?.device_type}
			offer={
				invite && {
					fileCount: invite.file_count,
					totalSize: invite.total_size,
					savePath:
						formatReceiveSavePath(savePath) ||
						t('common:receiver.noFolderSelected'),
				}
			}
			onDecline={() => respond(false)}
			onAccept={() => respond(true)}
		/>
	)
}

/** The sheet itself, props only (also used by the dev gallery). */
export function IncomingRequestView({
	open,
	onOpenChange,
	senderName,
	senderType,
	offer,
	onDecline,
	onAccept,
}: {
	open: boolean
	onOpenChange: (open: boolean) => void
	senderName: string
	senderType?: string
	offer: { fileCount: number; totalSize: number; savePath: string } | null
	onDecline: () => void
	onAccept: () => void
}) {
	const { t } = useTranslation()
	return (
		<Drawer open={open} onOpenChange={onOpenChange}>
			<DrawerPopup showBar>
				<DrawerHeader>
					<DrawerTitle>
						{t('common:incomingRequest.title', { name: senderName })}
					</DrawerTitle>
				</DrawerHeader>
				<DrawerPanel>
					{offer && (
						<div className="flex items-center gap-3">
							<DeviceIcon type={senderType} size="lg" />
							<div className="text-sm">
								<div className="font-medium">
									{t(
										offer.fileCount === 1
											? 'common:incoming.oneFile'
											: 'common:incoming.files',
										{ count: offer.fileCount }
									)}
								</div>
								<div className="text-muted-foreground">
									{offer.totalSize > 0 && `${formatFileSize(offer.totalSize)} · `}
									{t('common:incomingRequest.savesTo', { path: offer.savePath })}
								</div>
							</div>
						</div>
					)}
				</DrawerPanel>
				<DrawerFooter className="flex-row *:flex-1 *:rounded-full">
					<Button size="lg" variant="secondary" onClick={onDecline}>
						{t('common:incoming.decline')}
					</Button>
					<Button size="lg" onClick={onAccept}>
						{t('common:incoming.accept')}
					</Button>
				</DrawerFooter>
			</DrawerPopup>
		</Drawer>
	)
}
