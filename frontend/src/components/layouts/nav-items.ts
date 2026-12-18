import {
	ArrowDownToSquare,
	ClockArrowRotateLeft,
	Gear,
	LocationArrowFill,
} from '@gravity-ui/icons'
import type { GravityIcon } from '@/components/ds/icon'
import { IS_TAURI } from '@/lib/platform'
import { useReceivedMessageStore } from '@/store/received-message-store'
import { usePairedInviteStore } from '@/store/paired-invite-store'

export type AppNavItem = {
	key: 'send' | 'receive' | 'history' | 'settings'
	to: string
	icon: GravityIcon
	labelKey: string
}

export const PRIMARY_NAV: AppNavItem[] = [
	{ key: 'send', to: '/', icon: LocationArrowFill, labelKey: 'common:send' },
	{
		key: 'receive',
		to: '/receive',
		icon: ArrowDownToSquare,
		labelKey: 'common:receive',
	},
	// History reads the native transfer log; the web build has none.
	...(IS_TAURI
		? [
				{
					key: 'history' as const,
					to: '/history',
					icon: ClockArrowRotateLeft,
					labelKey: 'common:history.title',
				},
			]
		: []),
]

export const SETTINGS_NAV: AppNavItem = {
	key: 'settings',
	to: '/settings',
	icon: Gear,
	labelKey: 'common:settings.title',
}

/** Incoming requests waiting on Receive: a paired invite + unread messages. */
export function useIncomingCount(): number {
	const invite = usePairedInviteStore((s) => s.invite)
	const messages = useReceivedMessageStore((s) => s.queue.length)
	return (invite ? 1 : 0) + messages
}

export function isNavActive(item: AppNavItem, pathname: string): boolean {
	if (item.to === '/') return pathname === '/'
	return pathname === item.to || pathname.startsWith(`${item.to}/`)
}
