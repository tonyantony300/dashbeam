import MobileSettingSidebar from '../components/setting-sidebar/mobile-setting-sidebar'
import { AutoUpdate } from '../components/settings/auto-update'
import { BroadcastSettings } from '../components/settings/broadcast'
import { DebugMode } from '../components/settings/debug-mode'
import { Notifications } from '../components/settings/notifications'
import { RelayStatusSettings } from '../components/settings/relay-status'
import { SystemTray } from '../components/settings/system-tray/system-tray'
import { TransferHistorySettings } from '../components/settings/transfer-history'
import { useTranslation } from '../i18n'
import {
	IS_DESKTOP,
	IS_MAC_APP_STORE,
	IS_TAURI,
	IS_UPDATER_AVAILABLE,
} from '@/lib/platform'

export function SettingGeneralPage() {
	const { t } = useTranslation()
	return (
		<>
			<MobileSettingSidebar>
				{t('settings.navItems.general')}
			</MobileSettingSidebar>
			<BroadcastSettings />
			<RelayStatusSettings />
			{IS_TAURI && <Notifications />}
			{/* On macOS the section only holds autostart, which the sandbox blocks. */}
			{IS_DESKTOP && !IS_MAC_APP_STORE && <SystemTray />}
			{IS_TAURI && <TransferHistorySettings />}
			{IS_UPDATER_AVAILABLE && <AutoUpdate />}
			<DebugMode />
		</>
	)
}
