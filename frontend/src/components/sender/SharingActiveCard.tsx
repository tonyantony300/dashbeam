import { useState } from 'react'
import { useKeepScreenOn } from '@/hooks/use-keep-screen-on'
import { IS_MOBILE, IS_PAIRING_CAPABLE } from '@/lib/platform'
import { useTranslation } from '../../i18n/react-i18next-compat'
import type { SharingControlsProps } from '../../types/sender'
import {
	Sheet,
	SheetContent,
	SheetDescription,
	SheetHeader,
	SheetPanel,
	SheetTitle,
} from '../ui/sheet'
import { PairedDevicesPanel } from './PairedDevicesPanel'
import { ShareLinkPanel } from './ShareLinkPanel'

export function SharingActiveCard({
	selectedPaths,
	selectedPath,
	ticket,
	copySuccess,
	transferProgress,
	isTransporting,
	isCompleted,
	isBroadcastMode,
	activeConnectionCount = 0,
	pairedDevices = [],
	isNodeReady = false,
	isNodeStatusPending = false,
	pairedInviteStatus = {},
	onInvitePairedDevice,
	onInviteNearbyDevice,
	onCopyTicket,
	onStopSharing,
	onSetBroadcast,
}: SharingControlsProps) {
	const { t } = useTranslation()
	// A locked phone suspends the app and drops the share.
	useKeepScreenOn(!isCompleted)
	// Desktop shows the device list alongside the share link; mobile has no room,
	// so it starts collapsed behind the "send to a device" button.
	const [devicesOpen, setDevicesOpen] = useState(
		IS_PAIRING_CAPABLE && !IS_MOBILE
	)

	return (
		<>
			<ShareLinkPanel
				selectedPaths={selectedPaths}
				selectedPath={selectedPath}
				ticket={ticket}
				copySuccess={copySuccess}
				isTransporting={isTransporting}
				isCompleted={isCompleted}
				isBroadcastMode={isBroadcastMode}
				activeConnectionCount={activeConnectionCount}
				transferProgress={transferProgress}
				onCopyTicket={onCopyTicket}
				onSetBroadcast={onSetBroadcast}
				onStopSharing={onStopSharing}
				showPairedDevicesOption={IS_PAIRING_CAPABLE && !devicesOpen}
				onOpenPairedDevices={() => setDevicesOpen(true)}
			/>

			{IS_PAIRING_CAPABLE ? (
				<Sheet open={devicesOpen} onOpenChange={setDevicesOpen}>
					{/* Phones get a wider backdrop strip to tap-dismiss; the trimmed
					    gutters below keep the content width unchanged. */}
					<SheetContent
						side="right"
						inset
						className="max-sm:w-[calc(100%-(--spacing(16)))] sm:max-w-sm"
						focusPopupOnOpen={IS_MOBILE}
						safeArea
					>
						<SheetHeader className="max-sm:px-4">
							<SheetTitle>
								{t('common:sender.sharingActive.devices.title')}
							</SheetTitle>
							<SheetDescription>
								{t('common:sender.sharingActive.devices.hint')}
							</SheetDescription>
						</SheetHeader>
						<SheetPanel
							scrollFade={false}
							className="flex h-full min-h-0 flex-col overflow-hidden !pt-0 !pb-4 max-sm:px-4"
						>
							<PairedDevicesPanel
								pairedDevices={pairedDevices}
								pairedInviteStatus={pairedInviteStatus}
								isNodeReady={isNodeReady}
								isNodeStatusPending={isNodeStatusPending}
								hasTicket={Boolean(ticket)}
								onInvitePairedDevice={onInvitePairedDevice}
								onInviteNearbyDevice={onInviteNearbyDevice}
								onInviteSuccess={() => setDevicesOpen(false)}
								showHeader={false}
								showSearch
								isOpen={devicesOpen}
							/>
						</SheetPanel>
					</SheetContent>
				</Sheet>
			) : null}
		</>
	)
}
