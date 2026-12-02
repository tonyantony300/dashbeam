import { useEffect } from 'react'
import { Outlet, useNavigate } from 'react-router-dom'
import { toastManager } from '@/components/ui/toast'
import { HAS_CONTEXT_MENU_PLATFORM } from '@/hooks/use-context-menu-support'
import { useIsWindowsPortable } from '@/hooks/use-windows-portable'
import { useTranslation } from '@/i18n'
import { listen, listenForReceiveLinks } from '@/lib/platform-api'
import {
	IS_ANDROID,
	IS_LINUX,
	IS_MACOS,
	IS_MOBILE,
	IS_PAIRING_CAPABLE,
	IS_UPDATER_AVAILABLE,
	IS_WEB,
} from '@/lib/platform'
import { recipientsToInvite } from '@/lib/recipient-invites'
import { ticketFromReceiveLink } from '@/lib/receive-link'
import { relayFallbackToastDescriptionKey } from '@/lib/relay-fallback-toast'
import { RELAY_FELL_BACK } from '@/lib/transfer-events'
import { useCopyProgressStore } from '@/store/copy-progress-store'
import { usePairingDataStore } from '@/store/pairing-data-store'
import { useSenderStore } from '@/store/sender-store'
import { useAutostartFirstRun } from '../../hooks/useAutostartFirstRun'
import { useLaunchIntent } from '../../hooks/useLaunchIntent'
import { useShareIntake } from '../../hooks/useShareIntake'
import { useTrayLabels } from '../../hooks/useTrayLabels'
import { AppUpdater } from '../common/AppUpdater'
import { SupportPromptDialog } from '../common/SupportPromptDialog'
import { FileCopyProgressDialog } from '../common/FileCopyProgressDialog'
import { DeviceNodeSync } from '../pairing/DeviceNodeSync'
import { NearbyInviteDialog } from '../pairing/NearbyInviteDialog'
import {
	ReceiverProvider,
	useReceiverContext,
} from '../receiver/ReceiverProvider'
import { IncomingRequestSheet } from '../sections/IncomingRequestSheet'
import {
	PairRequestSheet,
	VerificationSheet,
} from '../sections/PairRequestSheet'
import { SenderProvider, useSenderContext } from '../sender/SenderProvider'
import { ContextMenuSync } from '../settings/system-tray/context-menu-toggle'
import { TitleBar } from '../TitleBar'

/** Share-sheet intake for the whole app; inside SenderProvider so it can reach the sender. */
function ShareIntake() {
	useShareIntake()
	return null
}

/** A receive link (deep link, or the page's own URL on load) fills the receive form. */
function ReceiveLinkIntake() {
	const { handleTicketChange } = useReceiverContext()
	const navigate = useNavigate()

	useEffect(() => {
		const unlisten = listenForReceiveLinks((url) => {
			const ticket = ticketFromReceiveLink(url)
			if (!ticket) return
			handleTicketChange(ticket)
			navigate('/receive')
		})
		return () => {
			void unlisten.then((stop) => stop())
		}
	}, [handleTicketChange, navigate])

	return null
}

/**
 * Offers the share to each recipient once it has a ticket. Mounted app-wide so
 * leaving Send before the ticket is ready still invites the recipient.
 */
function RecipientInviter() {
	const { onInvitePairedDevice, onInviteNearbyDevice } = useSenderContext()
	const ticket = useSenderStore((s) => s.ticket)
	const recipients = useSenderStore((s) => s.recipients)

	useEffect(() => {
		if (!ticket) return
		const { results, invites, markInvited, setResults } =
			useSenderStore.getState()
		const paired = usePairingDataStore.getState().devices
		for (const id of recipientsToInvite({
			ticket,
			recipients,
			results,
			invites,
		})) {
			markInvited(id, ticket)
			const invite = paired.some((d) => d.endpoint_id === id)
				? onInvitePairedDevice(id)
				: onInviteNearbyDevice(id)
			void invite.then((ok) =>
				setResults({ ...useSenderStore.getState().results, [id]: ok })
			)
		}
	}, [ticket, recipients, onInvitePairedDevice, onInviteNearbyDevice])

	return null
}

/** A file opened with DashBeam becomes the Send selection. */
function LaunchIntake() {
	useLaunchIntent()
	return null
}

/** Copy progress for shares and manual picks, shown on whatever screen is open. */
function CopyProgress() {
	const { isCopying, fileName, progress, totalBytes, cancel } =
		useCopyProgressStore()
	return (
		<FileCopyProgressDialog
			open={isCopying}
			fileName={fileName}
			progress={progress}
			totalBytes={totalBytes}
			onCancel={() => void cancel?.()}
		/>
	)
}

export function RootLayout() {
	const { t } = useTranslation('common')
	const { data: isWindowsPortable = false } = useIsWindowsPortable()
	useTrayLabels()
	useAutostartFirstRun()

	// Surface the custom->public relay fallback at transfer time so a user who
	// chose "custom for privacy" is not silently put on public relays.
	useEffect(() => {
		const unlisten = listen<string>(RELAY_FELL_BACK, (event) => {
			const descriptionKey = relayFallbackToastDescriptionKey(event.payload)
			if (!descriptionKey) return
			toastManager.add({
				title: t('footer.relay.fellBackToastTitle'),
				description: t(descriptionKey),
				type: 'warning',
			})
		})
		return () => {
			void unlisten.then((stop) => stop())
		}
	}, [t])

	return (
		<ReceiverProvider>
			<SenderProvider>
				<ReceiveLinkIntake />
				<LaunchIntake />
				<RecipientInviter />
				{/* Mounts the periodic check as well as the banner, so this gate decides
				    whether the app checks for updates at all — Android included. */}
				{IS_UPDATER_AVAILABLE && !isWindowsPortable && <AppUpdater />}
				{HAS_CONTEXT_MENU_PLATFORM && <ContextMenuSync />}
				{IS_PAIRING_CAPABLE && <DeviceNodeSync />}
				{IS_PAIRING_CAPABLE && <IncomingRequestSheet />}
				{IS_PAIRING_CAPABLE && <NearbyInviteDialog />}
				{IS_PAIRING_CAPABLE && <PairRequestSheet />}
				{IS_PAIRING_CAPABLE && <VerificationSheet />}
				{IS_MOBILE && <ShareIntake />}
				<CopyProgress />
				<SupportPromptDialog />
				<main
					className={
						IS_WEB
							? 'h-full flex flex-col relative glass-background select-none bg-background'
							: 'h-dvh flex flex-col relative glass-background select-none bg-background'
					}
				>
					{IS_LINUX && !IS_ANDROID && <TitleBar title={t('appTitle')} />}

					{IS_MACOS && (
						<div className="absolute w-full h-10 z-10" data-tauri-drag-region />
					)}
					<div className="min-h-0 flex-1">
						<Outlet />
					</div>
				</main>
			</SenderProvider>
		</ReceiverProvider>
	)
}
