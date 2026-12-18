import { Outlet } from 'react-router-dom'

import { AppRail } from './app-rail'
import { MobileTabBar } from './mobile-tab-bar'
import { TitleBar } from '../TitleBar'
import { useTranslation } from '@/i18n'
import { AppUpdater } from '../common/AppUpdater'
import { SupportPromptDialog } from '../common/SupportPromptDialog'
import { DeviceNodeSync } from '../pairing/DeviceNodeSync'
import { NearbyInviteDialog } from '../pairing/NearbyInviteDialog'
import { NearbyPairRequestDialog } from '../pairing/NearbyPairRequestDialog'
import { NearbyVerificationDialog } from '../pairing/NearbyVerificationDialog'
import { PairedInviteDialog } from '../pairing/PairedInviteDialog'
import { ReceivedMessageDialog } from '../receiver/ReceivedMessageDialog'
import { ReceiverProvider } from '../receiver/ReceiverProvider'
import { ContextMenuSync } from '../settings/system-tray/context-menu-toggle'
import { HAS_CONTEXT_MENU_PLATFORM } from '@/hooks/use-context-menu-support'
import { useIsWindowsPortable } from '@/hooks/use-windows-portable'
import { useAutostartFirstRun } from '../../hooks/useAutostartFirstRun'
import { useTrayLabels } from '../../hooks/useTrayLabels'
import {
	IS_ANDROID,
	IS_LINUX,
	IS_MACOS,
	IS_PAIRING_CAPABLE,
	IS_UPDATER_AVAILABLE,
	IS_WEB,
} from '@/lib/platform'
import { cn } from '@/lib/utils'

export function RootLayout() {
	const { t } = useTranslation('common')
	const { data: isWindowsPortable = false } = useIsWindowsPortable()
	useTrayLabels()
	useAutostartFirstRun()
	return (
		<ReceiverProvider>
			{/* Mounts the periodic check as well as the banner, so this gate decides
			    whether the app checks for updates at all — Android included. */}
			{IS_UPDATER_AVAILABLE && !isWindowsPortable && <AppUpdater />}
			{HAS_CONTEXT_MENU_PLATFORM && <ContextMenuSync />}
			{IS_PAIRING_CAPABLE && <DeviceNodeSync />}
			{IS_PAIRING_CAPABLE && <PairedInviteDialog />}
			{IS_PAIRING_CAPABLE && <NearbyInviteDialog />}
			{IS_PAIRING_CAPABLE && <NearbyPairRequestDialog />}
			{IS_PAIRING_CAPABLE && <NearbyVerificationDialog />}
			<SupportPromptDialog />
			<ReceivedMessageDialog />
			<main
				className={
					IS_WEB
						? 'h-full flex flex-col relative glass-background select-none bg-background'
						: 'h-dvh min-h-screen flex flex-col relative glass-background select-none bg-background'
				}
			>
				{IS_LINUX && !IS_ANDROID && <TitleBar title={t('appTitle')} />}

				{IS_MACOS && (
					<div className="absolute w-full h-10 z-10" data-tauri-drag-region />
				)}
				{/* Rail on wide windows, bottom tab bar under 640px (DESIGN.md §5). */}
				<div className="flex min-h-0 flex-1">
					<AppRail className={cn('hidden sm:flex', IS_MACOS && 'pt-11')} />
					{/* On narrow macOS windows the drag strip sits over the page header, so push the page below it. */}
					<div
						className={cn(
							'flex min-h-0 min-w-0 flex-1 flex-col',
							IS_MACOS && 'max-sm:pt-10'
						)}
					>
						<Outlet />
					</div>
				</div>
				<MobileTabBar className="sm:hidden" />
			</main>
		</ReceiverProvider>
	)
}
