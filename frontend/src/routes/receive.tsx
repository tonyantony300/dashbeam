
import { useNavigate } from 'react-router-dom'
import { useReceiverContext } from '@/components/receiver/ReceiverProvider'
import { ReceiveView } from '@/components/screens/ReceiveView'

import type { ReceiveVisibility } from '@/components/sections/VisibilityChoice'
import { toastManager } from '@/components/ui/toast'
import { usePairing } from '@/hooks/usePairing'
import { useTranslation } from '@/i18n'
import { contactName, setDiscoverability } from '@/lib/pairing-api'
import { IS_IOS, IS_NEARBY_CAPABLE, IS_WEB } from '@/lib/platform'
import { formatFileSize } from '@/lib/utils'
import { useAppSettingStore } from '@/store/app-setting'
import { usePairedInviteStore } from '@/store/paired-invite-store'
import { usePairingDataStore } from '@/store/pairing-data-store'

export function ReceivePage() {
	const { t } = useTranslation()
	const navigate = useNavigate()
	const r = useReceiverContext()
	const pairing = usePairing()
	const invite = usePairedInviteStore((s) => s.invite)
	const dismissed = usePairedInviteStore((s) => s.dismissed)
	const lastSender = usePairedInviteStore((s) => s.lastSender)
	const inviteSender = usePairingDataStore((s) =>
		s.devices.find(
			(d) =>
				d.endpoint_id.toLowerCase() === invite?.remote_endpoint_id.toLowerCase()
		)
	)
	const visibilityValue = useAppSettingStore((s) => s.discoverability)

	const me = pairing.thisDevice
	const myName = me?.display_name || ''

	const changeVisibility = async (value: ReceiveVisibility) => {
		if (value === visibilityValue) return
		try {
			await setDiscoverability(value)
			// Persist only what the node accepted, so the next startup matches.
			useAppSettingStore.getState().setDiscoverability(value)
		} catch (error) {
			toastManager.add({
				title: t('common:receiveScreen.visibilityFailed'),
				description: String(error),
				type: 'error',
			})
		}
	}

	const alert = {
		open: r.alertDialog.isOpen,
		title: r.alertDialog.title,
		description: r.alertDialog.description,
		onClose: r.closeAlert,
	}

	// An offer whose sheet was dismissed stays pending: list it here to reopen.
	const pendingOffer =
		invite && dismissed
			? {
					name:
						(inviteSender ? contactName(inviteSender) : invite.sender_name) ||
						t('common:incoming.unknownSender'),
					type: inviteSender?.device_type,
					what: t(
						invite.file_count === 1
							? 'common:incoming.oneFile'
							: 'common:incoming.files',
						{ count: invite.file_count }
					),
					onView: () => usePairedInviteStore.getState().setDismissed(false),
				}
			: null

	let view: React.ReactNode
	if (!r.isReceiving) {
		view = (
			<ReceiveView
				phase="idle"
				showIosNotice={IS_IOS}
				onOpenHistory={() => navigate('/history')}
				alert={alert}
				me={{ name: myName, type: me?.device_type }}
				visibility={
					IS_NEARBY_CAPABLE
						? { value: visibilityValue, onChange: changeVisibility }
						: null
				}
pendingOffer={pendingOffer}
				ticket={r.ticket}
				onTicketChange={r.handleTicketChange}
				onReceive={() => void r.handleReceive()}
				savePath={r.savePath}
				onBrowseFolder={r.handleBrowseFolder}
			/>
		)
	} else if (r.isCompleted && r.transferMetadata) {
		const m = r.transferMetadata
		const stopped = !!m.wasStopped
		view = (
			<ReceiveView
				phase="completed"
				showIosNotice={IS_IOS}
				onOpenHistory={() => navigate('/history')}
				alert={alert}
				stopped={stopped}
				fileName={m.fileName}
				fileSize={m.fileSize}
downloadPath={m.downloadPath}
					from={lastSender}
				canShowInFolder={!IS_WEB && !stopped}
				exportPending={r.isExportPending}
onDone={() => {
						usePairedInviteStore.getState().setLastSender(null)
						void r.resetForNewTransfer()
					}}
				onShowInFolder={() => void r.handleOpenFolder()}
			/>
		)
	} else {
		const p = r.transferProgress
		const current = p?.currentFileName ?? r.fileNames[0]
		view = (
			<ReceiveView
				phase="receiving"
				showIosNotice={IS_IOS}
				onOpenHistory={() => navigate('/history')}
				alert={alert}
				percentage={p?.percentage ?? 0}
				status={
					p
						? [
								current,
								`${formatFileSize(p.speedBps)}/s`,
								p.etaSeconds != null && `~${Math.ceil(p.etaSeconds)} s`,
							]
								.filter(Boolean)
								.join(' · ')
						: t('common:receiver.connectingToSender')
				}
				onCancel={() => void r.resetForNewTransfer()}
			/>
		)
	}

	return view
}
