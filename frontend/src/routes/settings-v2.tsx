import { CaretRightIcon } from '@phosphor-icons/react'
import type { ReactNode } from 'react'
import { ScreenShell } from '@/components/layouts/ScreenShell'
import { ListGroup, ListRow } from '@/components/sections/ListRow'
import { SectionHeading } from '@/components/sections/SectionHeading'
import { RelayStatusButton } from '@/components/RelayStatusButton'
import { AutoUpdate } from '@/components/settings/auto-update'
import { BroadcastSettings } from '@/components/settings/broadcast'
import { DebugMode } from '@/components/settings/debug-mode'
import { LanguageSelect } from '@/components/settings/language-select/language-select'
import { Notifications } from '@/components/settings/notifications'
import { PairedDevicesSection } from '@/components/settings/PairedDevicesSection'
import {
	DiscoverySettings,
	RelayChangeGuard,
	RelaySettings,
} from '@/components/settings/relay'
import { SystemTray } from '@/components/settings/system-tray/system-tray'
import { ThemeSelectRadio } from '@/components/settings/theme-select-radio/theme-select-radio'
import { ThisDeviceSection } from '@/components/settings/ThisDeviceSection'
import { TransferHistorySettings } from '@/components/settings/transfer-history'
import {
	Collapsible,
	CollapsiblePanel,
	CollapsibleTrigger,
} from '@/components/ui/collapsible'
import { useTranslation } from '@/i18n'
import { handleExternalLinkClick } from '@/lib/openExternalUrl'
import {
	IS_DESKTOP,
	IS_TAURI,
	IS_UPDATER_AVAILABLE,
	IS_WEB,
} from '@/lib/platform'
import {
	COMMUNITY_LINK,
	DONATE_LINK,
	DOWNLOAD_PAGE_LINK,
	GITHUB_REPO_LINK,
	VERSION_DISPLAY,
	WEBSITE_LINK,
} from '@/lib/version'

/** A headed group of rows. `show={false}` hides the heading too, so no group is ever empty. */
function Group({
	label,
	show = true,
	children,
}: {
	label: string
	show?: boolean
	children: ReactNode
}) {
	if (!show) return null
	return (
		<section className="flex flex-col gap-1">
			<SectionHeading>{label}</SectionHeading>
			{children}
		</section>
	)
}

const LINKS = [
	...(IS_WEB ? [{ href: DOWNLOAD_PAGE_LINK, key: 'webPromo.download' }] : []),
	{ href: WEBSITE_LINK, key: 'webPromo.website' },
	{ href: GITHUB_REPO_LINK, key: 'webPromo.github' },
	{ href: COMMUNITY_LINK, key: 'webPromo.community' },
	{ href: DONATE_LINK, key: 'webPromo.buyMeACoffee' },
] as const

/** Version, relay status and project links: what the old footer carried. */
function About() {
	const { t } = useTranslation('common')
	return (
		<ListGroup>
			<ListRow
				title={t('settingsScreen.version')}
				trailing={
					<span className="text-muted-foreground text-sm tabular-nums">
						{VERSION_DISPLAY}
					</span>
				}
			/>
			<ListRow
				title={t('settingsScreen.relay')}
				trailing={<RelayStatusButton />}
			/>
			{IS_WEB && <ListRow wrap title={t('webPromo.notice')} />}
			<li className="px-3 py-3">
				<nav
					aria-label={t('webPromo.linksLabel')}
					className="flex flex-wrap gap-x-4 gap-y-2 text-sm"
				>
					{LINKS.map(({ href, key }) => (
						<a
							key={href}
							href={href}
							onClick={(event) => handleExternalLinkClick(event, href)}
							target="_blank"
							rel="noopener noreferrer"
							className="rounded-sm text-muted-foreground underline decoration-muted-foreground/40 underline-offset-4 outline-none transition-colors hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring"
						>
							{t(key)}
						</a>
					))}
				</nav>
			</li>
		</ListGroup>
	)
}

/** Settings sections: this device, paired devices, receiving, app, about, then advanced (collapsed). */
export function SettingsPage2() {
	const { t } = useTranslation()
	return (
		<ScreenShell title={t('common:settingsScreen.title')} nav="settings">
			<Group label={t('common:settingsScreen.thisDevice')}>
				<ThisDeviceSection />
			</Group>
			<Group label={t('common:settingsScreen.pairedDevices')}>
				<PairedDevicesSection />
			</Group>
			<Group label={t('common:settingsScreen.receiving')} show={IS_TAURI}>
				<ListGroup>
					<Notifications />
				</ListGroup>
			</Group>
			<Group label={t('common:settingsScreen.app')}>
				<ListGroup>
					<ThemeSelectRadio />
					<LanguageSelect />
					{IS_DESKTOP && <SystemTray />}
					{IS_TAURI && <TransferHistorySettings />}
					{IS_UPDATER_AVAILABLE && <AutoUpdate />}
				</ListGroup>
			</Group>
			<Group label={t('common:settingsScreen.about')}>
				<About />
			</Group>
			<Collapsible className="flex flex-col gap-1">
				<CollapsibleTrigger className="group/adv flex min-h-7 items-center gap-1 self-start rounded-md font-semibold text-sm outline-none focus-visible:ring-2 focus-visible:ring-ring">
					<CaretRightIcon
						aria-hidden="true"
						className="size-4 text-muted-foreground transition-transform motion-reduce:transition-none group-data-panel-open/adv:rotate-90"
					/>
					{t('common:settingsScreen.advanced')}
				</CollapsibleTrigger>
				<CollapsiblePanel className="-mx-3 px-3">
					<ListGroup>
						<BroadcastSettings />
						<RelaySettings />
						<DiscoverySettings />
						<DebugMode />
					</ListGroup>
				</CollapsiblePanel>
			</Collapsible>
			{/* Warns about relay/discovery changes and pushes them to the device node on leaving. */}
			<RelayChangeGuard />
		</ScreenShell>
	)
}
