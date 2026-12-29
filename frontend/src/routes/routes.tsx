import { createBrowserRouter, Navigate } from 'react-router-dom'
import { RootLayout } from '@/components/layouts/RootLayout'
import { getRouterBasename } from '@/lib/router-basename'
import { IndexPage } from '.'

// Everything but the transfer page, in one chunk: the app always opens on `/`.
const loadPages = () => import('./secondary-pages')

type SecondaryPage = keyof Awaited<ReturnType<typeof loadPages>>

// The router stays on the current page while `lazy` loads, so there is no
// fallback to flash.
const page = (name: SecondaryPage) => ({
	lazy: async () => ({ Component: (await loadPages())[name] }),
})

export function prefetchPages(): void {
	loadPages().catch(() => {
		// The navigation that needs it reports the failure.
	})
}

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
					...page('HistoryPage'),
				},
				{
					path: '/settings',
					...page('SettingLayout'),
					children: [
						{
							index: true,
							...page('SettingGeneralPage'),
						},
						{
							path: 'appearance',
							...page('SettingsPage'),
						},
						{
							path: 'general',
							element: <Navigate to="/settings" replace />,
						},
						{
							path: 'network',
							...page('SettingNetworkPage'),
						},
						{
							path: 'devices',
							...page('SettingDevicesPage'),
						},
						{
							path: 'changelog',
							...page('SettingChangelogPage'),
						},
					],
				},
			],
		},
		{
			path: '*',
			...page('NotFoundPage'),
		},
	],
	{ basename: getRouterBasename() }
)

/** On the web a lazy page can be opened directly; wait for it to load. */
export function routerReady(): Promise<void> {
	return new Promise((resolve) => {
		if (routers.state.initialized) return resolve()
		const unsubscribe = routers.subscribe((state) => {
			if (!state.initialized) return
			unsubscribe()
			resolve()
		})
	})
}
