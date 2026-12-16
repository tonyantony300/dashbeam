import { createBrowserRouter, Navigate } from 'react-router-dom'
import { RootLayout } from '@/components/layouts/RootLayout'
import { getRouterBasename } from '@/lib/router-basename'
import { SettingLayout } from '../components/layouts/SettingLayout'
import { IndexPage } from '.'
import { HistoryPage } from './history'
import { NotFoundPage } from './notfound'
import { SettingChangelogPage } from './settings.changelog'
import {
	AboutPage,
	NetworkPage,
	NotificationsPage,
	PairedDevicesPage,
	PreferencesPage,
	PrivacyPage,
	SettingsIndexPage,
	ThisDevicePage,
	TransfersPage,
} from './settings.sections'

export interface RouteConfig {
	path: string
	element: JSX.Element
}

export const routers = createBrowserRouter(
	[
		{
			path: '/',
			Component: RootLayout,
			children: [
				{
					index: true,
					Component: IndexPage,
				},
				{
					path: '/receive',
					Component: IndexPage,
				},
				{
					path: '/history',
					Component: HistoryPage,
				},
				{
					path: '/settings',
					Component: SettingLayout,
					children: [
						{ index: true, Component: SettingsIndexPage },
						{ path: 'this-device', Component: ThisDevicePage },
						{ path: 'devices', Component: PairedDevicesPage },
						{ path: 'transfers', Component: TransfersPage },
						{ path: 'notifications', Component: NotificationsPage },
						{ path: 'preferences', Component: PreferencesPage },
						{ path: 'network', Component: NetworkPage },
						{ path: 'privacy', Component: PrivacyPage },
						{ path: 'about', Component: AboutPage },
						{ path: 'changelog', Component: SettingChangelogPage },
						// Older links into Settings.
						{
							path: 'appearance',
							element: <Navigate to="/settings/preferences" replace />,
						},
						{
							path: 'language',
							element: <Navigate to="/settings/preferences" replace />,
						},
						{
							path: 'general',
							element: <Navigate to="/settings/transfers" replace />,
						},
					],
				},
			],
		},
		{
			path: '*',
			Component: NotFoundPage,
		},
	],
	{ basename: getRouterBasename() }
)
