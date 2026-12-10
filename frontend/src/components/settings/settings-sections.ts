import {
	ArrowUpFromSquare,
	Bell,
	BroadcastSignal,
	CircleInfo,
	Display,
	Globe,
	Palette,
	ShieldCheck,
	Smartphone,
} from '@gravity-ui/icons'
import type { GravityIcon } from '@/components/ds/icon'
import {
	IS_DESKTOP,
	IS_NEARBY_CAPABLE,
	IS_PAIRING_CAPABLE,
	IS_TAURI,
} from '@/lib/platform'

export type SettingsSection = {
	path: string
	icon: GravityIcon
	labelKey: string
	descKey: string
}

export type SettingsGroupDef = {
	labelKey: string
	items: SettingsSection[]
}

const section = (
	path: string,
	icon: GravityIcon,
	key: string
): SettingsSection => ({
	path,
	icon,
	labelKey: `common:settingsPage.sections.${key}.title`,
	descKey: `common:settingsPage.sections.${key}.desc`,
})

/** Double-sidebar Settings nav (DESIGN.md §6): Devices / App / Connection. */
export const SETTINGS_GROUPS: SettingsGroupDef[] = [
	{
		labelKey: 'common:settingsPage.groups.devices',
		items: [
			section('this-device', Display, 'thisDevice'),
			...(IS_PAIRING_CAPABLE
				? [section('devices', Smartphone, 'devices')]
				: []),
		],
	},
	{
		labelKey: 'common:settingsPage.groups.app',
		items: [
			section('transfers', ArrowUpFromSquare, 'transfers'),
			...(IS_TAURI ? [section('notifications', Bell, 'notifications')] : []),
			section('appearance', Palette, 'appearance'),
			section('language', Globe, 'language'),
		],
	},
	{
		labelKey: 'common:settingsPage.groups.connection',
		items: [
			section('network', BroadcastSignal, 'network'),
			...(IS_NEARBY_CAPABLE || IS_DESKTOP
				? [section('privacy', ShieldCheck, 'privacy')]
				: []),
			section('about', CircleInfo, 'about'),
		],
	},
]

export const ALL_SECTIONS = SETTINGS_GROUPS.flatMap((g) => g.items)
