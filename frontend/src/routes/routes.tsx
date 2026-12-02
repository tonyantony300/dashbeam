import { createBrowserRouter, redirect } from 'react-router-dom'
import { RootLayout } from '@/components/layouts/RootLayout'
import { getRouterBasename } from '@/lib/router-basename'
import { HistoryPage2 } from './history-v2'
import { NotFoundPage } from './notfound'
import { ReceivePage } from './receive'
import { SendPage } from './send'
import { SettingsPage2 } from './settings-v2'

export const routers = createBrowserRouter(
	[
		{
			path: '/',
			Component: RootLayout,
			children: [
				{ index: true, Component: SendPage },
				{ path: '/receive', Component: ReceivePage },
				{ path: '/history', Component: HistoryPage2 },
				{ path: '/settings/*', Component: SettingsPage2 },
				// Retired screens: Contacts and Me now live in Settings, Outbox in Send.
				{ path: '/contacts', loader: () => redirect('/settings') },
				{ path: '/me', loader: () => redirect('/settings') },
				{ path: '/outbox', loader: () => redirect('/') },
			],
		},
		// Dev-only UX prototype; dropped from production builds.
		...(import.meta.env.DEV || import.meta.env.VITE_UX_PROTOTYPE === '1'
			? [
					{
						path: '/__ux',
						lazy: async () => ({
							Component: (await import('@/ux-prototype/UxGallery')).default,
						}),
					},
				]
			: []),
		{ path: '*', Component: NotFoundPage },
	],
	{ basename: getRouterBasename() }
)
