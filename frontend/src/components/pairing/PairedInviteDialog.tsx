import { useRef } from 'react'
import { useLocation, useNavigate } from 'react-router-dom'
import { useTranslation } from '@/i18n'
import { acceptInviteAndAcknowledge } from '@/lib/invite-acceptance'
import {
	isTextInvite,
	respondPairedInvite,
	trustPairedDevice,
} from '@/lib/pairing-api'
import { IS_ANDROID, IS_PAIRING_CAPABLE, IS_WEB } from '@/lib/platform'
import { supportsWebSaveLocationPicker } from '@/lib/platform-api'
import { formatReceiveSavePath } from '@/lib/receive-save-path'
import { formatFileSize } from '@/lib/utils'
import { usePairedInviteStore } from '@/store/paired-invite-store'
import { usePairingDataStore } from '@/store/pairing-data-store'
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

export function PairedInviteDialog() {
	const { t } = useTranslation()
	const navigate = useNavigate()
	const location = useLocation()
	const invite = usePairedInviteStore((s) => s.invite)
	const setInvite = usePairedInviteStore((s) => s.setInvite)
	const acceptPairedInvite = useReceiverActionsStore(
		(s) => s.acceptPairedInvite
	)
	const browseSaveFolder = useReceiverActionsStore((s) => s.browseSaveFolder)
	const savePath = useReceiverActionsStore((s) => s.savePath)
	// Ticket currently being handed to the receiver. The dialog stays open
	// until local acceptance starts, so guard against a second click or a
	// decline racing that hand-off.
	const acceptingTicketRef = useRef<string | null>(null)

	const notifyInviteResponse = (
		invite: { remote_endpoint_id: string; blob_ticket: string },
		accepted: boolean
	) => {
		void respondPairedInvite(
			invite.remote_endpoint_id,
			accepted,
			invite.blob_ticket
		).catch(() => {
			// Best-effort notify; accept/decline UI already proceeded.
		})
	}

	const decline = () => {
		if (acceptingTicketRef.current !== null) return
		const current = usePairedInviteStore.getState().invite
		if (!current) return
		setInvite(null)
		notifyInviteResponse(current, false)
	}

	const accept = async (options?: { trustDevice?: boolean }) => {
		const current = usePairedInviteStore.getState().invite
		if (!current) return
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
		const trustDevice = async () => {
			try {
				await trustPairedDevice(endpointId, true)
				usePairingDataStore
					.getState()
					.setDevices((devices) =>
						devices.map((device) =>
							device.endpoint_id.toLowerCase() === endpointId.toLowerCase()
								? { ...device, trusted: true }
								: device
						)
					)
			} catch (error) {
				// The message can still be opened; only the trust change failed.
				console.error('Failed to trust device:', error)
				toastManager.add({
					title: t('common:settings.devices.trustFailed'),
					type: 'error',
				})
			}
		}
		acceptingTicketRef.current = ticket
		try {
			await acceptInviteAndAcknowledge({
				accept: (onAccepted) =>
					acceptPairedInvite(current, {
						onAccepted: () => {
							acceptingTicketRef.current = null
							if (options?.trustDevice) void trustDevice()
							onAccepted()
						},
					}),
				onAccepted: () => {
					// Only clear the dialog once local acceptance has begun; a
					// busy receiver leaves it open so the user can retry.
					const live = usePairedInviteStore.getState().invite
					if (live?.blob_ticket !== ticket) return
					setInvite(null)
					// A message opens over whatever screen is showing.
					if (!isTextInvite(current) && location.pathname !== '/') {
						navigate('/')
					}
				},
				acknowledge: () => respondPairedInvite(endpointId, true, ticket),
			})
		} finally {
			if (acceptingTicketRef.current === ticket) {
				acceptingTicketRef.current = null
			}
		}
	}

	/** Opens this message and stops asking for this device from now on. */
	const trustAndAccept = async () => {
		await accept({ trustDevice: true })
	}

	const changeFolder = async () => {
		if (!browseSaveFolder) {
			toastManager.add({
				title: t('common:errors.receiveFailed'),
				description: t('common:receiver.openReceiveTabHint'),
				type: 'warning',
			})
			return
		}
		await browseSaveFolder()
	}

	if (!IS_PAIRING_CAPABLE) return null

	const canPickSaveLocation = IS_WEB ? supportsWebSaveLocationPicker() : true
	const savePathDisplay = formatReceiveSavePath(savePath)
	const noSaveLocationText =
		IS_WEB && !canPickSaveLocation
			? t('common:receiver.browserDownloadsFallback')
			: IS_ANDROID
				? t('common:receiver.appDownloadsDefault')
				: t('common:receiver.noFolderSelected')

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
							? t('common:receiver.message.fromPairedTitle')
							: t('common:receiver.receiveFromPairedTitle')}
					</AlertDialogTitle>
					<AlertDialogDescription>
						{isText
							? t('common:receiver.message.wantsToSend', {
									sender: invite.sender_name,
								})
							: invite
								? invite.total_size > 0
									? t('common:receiver.receiveFromPairedDescription', {
											sender: invite.sender_name,
											count: invite.file_count,
											size: formatFileSize(invite.total_size),
										})
									: t('common:receiver.receiveFromPairedDescriptionNoSize', {
											sender: invite.sender_name,
											count: invite.file_count,
										})
								: ''}
					</AlertDialogDescription>
				</AlertDialogHeader>
				{isText ? (
					<div className="space-y-2 px-6 pb-4">
						<InviteMessagePreview text={invite.text_preview} />
						<p className="text-muted-foreground text-xs">
							{t('common:receiver.message.trustHint')}
						</p>
					</div>
				) : null}
				<div className={`space-y-2 px-6 pb-4 ${isText ? 'hidden' : ''}`}>
					<p className="text-xs font-medium text-muted-foreground">
						{t('common:receiver.pairedInvite.saveTo')}
					</p>
					<div className="flex items-center gap-2 rounded-md border bg-muted/30 px-3 py-2">
						<p className="min-w-0 flex-1 truncate font-mono text-xs">
							{savePathDisplay || noSaveLocationText}
						</p>
						{canPickSaveLocation ? (
							<Button
								type="button"
								variant="outline"
								size="xs"
								className="shrink-0"
								onClick={changeFolder}
							>
								{t('common:receiver.pairedInvite.changeFolder')}
							</Button>
						) : null}
					</div>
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
					{isText ? (
						<Button
							size="sm"
							variant="outline"
							onClick={() => void trustAndAccept()}
						>
							{t('common:receiver.message.trustAndOpen')}
						</Button>
					) : null}
					<Button size="sm" onClick={() => void accept()}>
						{isText
							? t('common:receiver.message.open')
							: t('common:receiver.acceptInvite')}
					</Button>
				</AlertDialogFooter>
			</AlertDialogContent>
		</AlertDialog>
	)
}
