import { Display, Smartphone, ThunderboltFill } from '@gravity-ui/icons'
import { Link, useLocation } from 'react-router-dom'
import { Icon } from '@/components/ds/icon'
import { Tile } from '@/components/ds/tile'
import { Tooltip, TooltipPopup, TooltipTrigger } from '@/components/ui/tooltip'
import { useTranslation } from '@/i18n'
import { IS_MOBILE, IS_PAIRING_CAPABLE } from '@/lib/platform'
import { cn } from '@/lib/utils'
import { useAppSettingStore } from '@/store/app-setting'
import { useNodeCapabilityStore } from '@/store/node-capability-store'
import { usePairingDataStore } from '@/store/pairing-data-store'
import { RelayStatusButton } from '../RelayStatusButton'
import {
	type AppNavItem,
	isNavActive,
	PRIMARY_NAV,
	SETTINGS_NAV,
	useIncomingCount,
} from './nav-items'

function RailItem({
	item,
	active,
	count,
}: {
	item: AppNavItem
	active: boolean
	count?: number
}) {
	const { t } = useTranslation()
	const label = t(item.labelKey)
	return (
		<Tooltip>
			<TooltipTrigger
				render={
					<Link
						to={item.to}
						aria-label={label}
						aria-current={active ? 'page' : undefined}
						className={cn(
							'relative flex size-10 items-center justify-center rounded-md outline-none transition-colors duration-150 focus-visible:ring-2 focus-visible:ring-foreground-tertiary/40',
							active
								? 'bg-raised text-foreground shadow-pill'
								: 'text-foreground-secondary hover:bg-surface hover:text-foreground'
						)}
					/>
				}
			>
				<Icon icon={item.icon} />
				{count ? (
					<span className="absolute top-[3px] right-[3px] h-4 min-w-4 rounded-full bg-info px-1 text-center font-semibold text-[10px] text-primary-foreground leading-4 tabular-nums ring-2 ring-sidebar">
						{count}
					</span>
				) : null}
			</TooltipTrigger>
			<TooltipPopup side="right">{label}</TooltipPopup>
		</Tooltip>
	)
}

/** This device in the rail foot: tile with presence, name + status on hover. */
function ThisDeviceTile() {
	const { t } = useTranslation()
	const thisDevice = usePairingDataStore((s) => s.thisDevice)
	const nodeStatus = useNodeCapabilityStore((s) => s.nodeStatus)
	const online = nodeStatus.status === 'ready'
	const connecting = nodeStatus.status === 'starting'
	const status = online
		? nodeStatus.network_ready === false
			? t('common:shell.lanOnly')
			: t('common:shell.online')
		: connecting
			? t('common:shell.connecting')
			: t('common:shell.offline')
	return (
		<Tooltip>
			<TooltipTrigger
				render={
					<Link
						to="/settings/this-device"
						aria-label={`${thisDevice?.display_name ?? t('common:shell.thisDevice')} · ${status}`}
						className="rounded-md outline-none focus-visible:ring-2 focus-visible:ring-foreground-tertiary/40"
					/>
				}
			>
				<Tile
					presence={online ? 'online' : 'offline'}
					className="bg-transparent"
				>
					<Icon icon={IS_MOBILE ? Smartphone : Display} />
				</Tile>
			</TooltipTrigger>
			<TooltipPopup side="right">
				<span className="flex flex-col gap-0.5 px-1 py-0.5">
					<span className="font-medium text-foreground">
						{thisDevice?.display_name ?? t('common:shell.thisDevice')}
					</span>
					<span className="text-foreground-secondary">{status}</span>
				</span>
			</TooltipPopup>
		</Tooltip>
	)
}

/** Narrow app rail (60px) for desktop and wide windows (DESIGN.md §4). */
export function AppRail({ className }: { className?: string }) {
	const { pathname } = useLocation()
	const incoming = useIncomingCount()
	const showRelayStatus = useAppSettingStore((s) => s.showRelayStatus)
	return (
		<nav
			aria-label="Main"
			className={cn(
				'flex h-full w-[60px] shrink-0 flex-col items-center gap-5 border-line border-e bg-sidebar pt-4 pb-3.5',
				className
			)}
		>
			<span className="flex size-[30px] items-center justify-center rounded-sm bg-foreground text-primary-foreground">
				<Icon icon={ThunderboltFill} size="sm" />
			</span>
			<div className="flex flex-col items-center gap-1">
				{PRIMARY_NAV.map((item) => (
					<RailItem
						key={item.key}
						item={item}
						active={isNavActive(item, pathname)}
						count={item.key === 'receive' ? incoming : undefined}
					/>
				))}
			</div>
			<div className="mt-auto flex flex-col items-center gap-2">
				{showRelayStatus ? <RelayStatusButton /> : null}
				<RailItem
					item={SETTINGS_NAV}
					active={isNavActive(SETTINGS_NAV, pathname)}
				/>
				{IS_PAIRING_CAPABLE ? <ThisDeviceTile /> : null}
			</div>
		</nav>
	)
}
