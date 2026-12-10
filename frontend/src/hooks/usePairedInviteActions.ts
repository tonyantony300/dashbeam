import { useLocation, useNavigate } from 'react-router-dom'
import { toastManager } from '@/components/ui/toast'
import { useTranslation } from '@/i18n'
import {
	isTextInvite,
	respondPairedInvite,
	trustPairedDevice,
} from '@/lib/pairing-api'
import { usePairedInviteStore } from '@/store/paired-invite-store'
import { usePairingDataStore } from '@/store/pairing-data-store'
import { useReceiverActionsStore } from '@/store/receiver-actions-store'

/**
 * Accept / decline / trust-and-accept for the pending paired invite. Shared by
 * the Receive page's request card and the dialog shown on other screens.
 */
export function usePairedInviteActions() {
	const { t } = useTranslation()
	const navigate = useNavigate()
	const location = useLocation()
	const setInvite = usePairedInviteStore((s) => s.setInvite)
	const acceptPairedInvite = useReceiverActionsStore(
		(s) => s.acceptPairedInvite
	)

	const notifyInviteResponse = (endpointId: string, accepted: boolean) => {
		void respondPairedInvite(endpointId, accepted).catch(() => {
			// Best-effort notify; accept/decline UI already proceeded.
		})
	}

	const decline = () => {
		const current = usePairedInviteStore.getState().invite
		if (!current) return
		setInvite(null)
		notifyInviteResponse(current.remote_endpoint_id, false)
	}

	const accept = async () => {
		const current = usePairedInviteStore.getState().invite
		if (!current) return
		if (!acceptPairedInvite) {
			toastManager.add({
				title: t('common:errors.receiveFailed'),
				description: t('common:receiver.openReceiveTabHint'),
				type: 'warning',
			})
			return
		}

		setInvite(null)
		notifyInviteResponse(current.remote_endpoint_id, true)
		// A message opens over whatever screen is showing.
		if (!isTextInvite(current) && location.pathname !== '/receive') {
			navigate('/receive')
		}
		try {
			await acceptPairedInvite(current)
		} catch {
			// receiveWithTicket / accept path surfaces its own errors
		}
	}

	/** Opens this message and stops asking for this device from now on. */
	const trustAndAccept = async () => {
		const current = usePairedInviteStore.getState().invite
		if (!current) return
		const endpointId = current.remote_endpoint_id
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
		await accept()
	}

	return { accept, decline, trustAndAccept }
}
