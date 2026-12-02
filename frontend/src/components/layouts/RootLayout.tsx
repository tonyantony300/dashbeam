import { Outlet } from 'react-router-dom'
import { HAS_CONTEXT_MENU_PLATFORM } from '@/hooks/use-context-menu-support'
import { useIsWindowsPortable } from '@/hooks/use-windows-portable'
import { useTranslation } from '@/i18n'
import {
	IS_ANDROID,
	IS_LINUX,
	IS_MACOS,
	IS_MOBILE,
	IS_PAIRING_CAPABLE,
	IS_UPDATER_AVAILABLE,
	IS_WEB,
} from '@/lib/platform'
import { useCopyProgressStore } from '@/store/copy-progress-store'
import { useAutostartFirstRun } from '../../hooks/useAutostartFirstRun'
import { useShareIntake } from '../../hooks/useShareIntake'
import { useTrayLabels } from '../../hooks/useTrayLabels'
import { AppUpdater } from '../common/AppUpdater'
import { SupportPromptDialog } from '../common/SupportPromptDialog'
import { FileCopyProgressDialog } from '../common/FileCopyProgressDialog'
import { DeviceNodeSync } from '../pairing/DeviceNodeSync'
import { NearbyInviteDialog } from '../pairing/NearbyInviteDialog'
import { ReceiverProvider } from '../receiver/ReceiverProvider'
import { IncomingRequestSheet } from '../sections/IncomingRequestSheet'
import {
	PairRequestSheet,
	VerificationSheet,
} from '../sections/PairRequestSheet'
import { SenderProvider } from '../sender/SenderProvider'
import { ContextMenuSync } from '../settings/system-tray/context-menu-toggle'
import { TitleBar } from '../TitleBar'

/** Share-sheet intake for the whole app; inside SenderProvider so it can reach the sender. */
function ShareIntake() {
	useShareIntake()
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

	return (
		<ReceiverProvider>
			<SenderProvider>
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
