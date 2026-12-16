import { ChevronRight } from '@gravity-ui/icons'
import { Link, Navigate } from 'react-router-dom'
import { Icon } from '@/components/ds/icon'
import { SettingsGroup } from '@/components/ds/settings-group'
import { SettingsNav } from '@/components/layouts/SettingLayout'
import { AutoUpdate } from '@/components/settings/auto-update'
import { BroadcastSettings } from '@/components/settings/broadcast'
import { DebugMode } from '@/components/settings/debug-mode'
import { DevicesSettings } from '@/components/settings/devices/devices-settings'
import { DiscoverabilitySetting } from '@/components/settings/discoverability'
import { LanguageSelect } from '@/components/settings/language-select/language-select'
import { Notifications } from '@/components/settings/notifications'
import { DiscoverySettings, RelaySettings } from '@/components/settings/relay'
import { RelayStatusSettings } from '@/components/settings/relay-status'
import { SystemTray } from '@/components/settings/system-tray/system-tray'
import { ThemeSelectRadio } from '@/components/settings/theme-select-radio/theme-select-radio'
import { TransferHistorySettings } from '@/components/settings/transfer-history'
import { useIsCompact } from '@/hooks/use-compact'
import { useTranslation } from '@/i18n'
import { handleExternalLinkClick } from '@/lib/openExternalUrl'
import {
	IS_DESKTOP,
	IS_MAC_APP_STORE,
	IS_NEARBY_CAPABLE,
	IS_PAIRING_CAPABLE,
	IS_STORE_BUILD,
	IS_TAURI,
	IS_UPDATER_AVAILABLE,
} from '@/lib/platform'
import {
	DONATE_LINK,
	GITHUB_REPO_LINK,
	VERSION_DISPLAY,
	WEBSITE_LINK,
} from '@/lib/version'

/** Desktop opens the first section; phones get the section list. */
export function SettingsIndexPage() {
	const { t } = useTranslation()
	const compact = useIsCompact()
	if (!compact) return <Navigate to="/settings/this-device" replace />
	return (
		<>
			<h1 className="text-title text-foreground">
				{t('common:settings.title')}
			</h1>
			<SettingsNav variant="page" />
		</>
	)
}

export function ThisDevicePage() {
	return (
		<>
			{IS_PAIRING_CAPABLE ? <DevicesSettings section="this" /> : null}
			{/* On macOS the section only holds autostart, which the sandbox blocks. */}
			{IS_DESKTOP && !IS_MAC_APP_STORE ? <SystemTray /> : null}
		</>
	)
}

export function PairedDevicesPage() {
	return <DevicesSettings section="paired" />
}

export function TransfersPage() {
	return (
		<>
			<BroadcastSettings />
			{IS_TAURI ? <TransferHistorySettings /> : null}
		</>
	)
}

export function NotificationsPage() {
	return <Notifications />
}

/** Appearance and language on one page (Jaden, 2026-12-16). */
export function PreferencesPage() {
	return (
		<>
			<ThemeSelectRadio />
			<LanguageSelect />
		</>
	)
}

export function NetworkPage() {
	return (
		<>
			<RelaySettings />
			<DiscoverySettings />
			<RelayStatusSettings />
		</>
	)
}

export function PrivacyPage() {
	return <>{IS_NEARBY_CAPABLE ? <DiscoverabilitySetting /> : null}</>
}

function ExternalRow({ href, label }: { href: string; label: string }) {
	return (
		<a
			href={href}
			target="_blank"
			rel="noopener noreferrer"
			onClick={(event) => handleExternalLinkClick(event, href)}
			className="flex min-h-12 items-center justify-between gap-3 px-3 text-label text-foreground hover:bg-surface"
		>
			{label}
			<Icon
				icon={ChevronRight}
				size="sm"
				className="text-foreground-tertiary"
			/>
		</a>
	)
}

export function AboutPage() {
	const { t } = useTranslation()
	return (
		<>
			<SettingsGroup
				title={t('common:settingsPage.about.app')}
				desc={t('common:settingsPage.about.version', {
					version: VERSION_DISPLAY,
				})}
			>
				<Link
					to="/settings/changelog"
					className="flex min-h-12 items-center justify-between gap-3 px-3 text-label text-foreground hover:bg-surface"
				>
					{t('common:settingsPage.about.changelog')}
					<Icon
						icon={ChevronRight}
						size="sm"
						className="text-foreground-tertiary"
					/>
				</Link>
				<ExternalRow
					href={WEBSITE_LINK}
					label={t('common:settingsPage.about.website')}
				/>
				<ExternalRow
					href={GITHUB_REPO_LINK}
					label={t('common:settingsPage.about.source')}
				/>
				{IS_STORE_BUILD ? null : (
					<ExternalRow
						href={DONATE_LINK}
						label={t('common:settingsPage.about.donate')}
					/>
				)}
			</SettingsGroup>
			{IS_UPDATER_AVAILABLE ? <AutoUpdate /> : null}
			<DebugMode />
		</>
	)
}
