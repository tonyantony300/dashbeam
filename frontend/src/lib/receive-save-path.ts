import { i18n } from '@/i18n'
import { formatIosLocation } from '@/lib/ios-location'
import { IS_ANDROID, IS_IOS } from '@/lib/platform'

let iosDocumentsPath: string | null = null
let iosDocumentsPathLoad: Promise<void> | null = null

/**
 * Resolves the app's Documents folder, which `formatReceiveSavePath` needs to
 * recognise it. Await before showing a path; later calls reuse the first.
 */
export function loadIosDocumentsPath(): Promise<void> {
	if (!IS_IOS) return Promise.resolve()
	iosDocumentsPathLoad ??= import('@tauri-apps/api/path')
		.then(({ documentDir }) => documentDir())
		.then((path) => {
			iosDocumentsPath = path
		})
		.catch((error) => {
			console.error('Failed to resolve the Documents folder:', error)
		})
	return iosDocumentsPathLoad
}

export function formatReceiveSavePath(path: string | undefined | null): string {
	if (!path) return ''

	if (IS_IOS) {
		void loadIosDocumentsPath()
		return formatIosLocation(path, {
			documentsPath: iosDocumentsPath,
			onMyDevice: i18n.t('common:transfer.onMyIphone'),
			appName: 'DashBeam',
			iCloudDrive: i18n.t('common:transfer.iCloudDrive'),
		})
	}

	if (!IS_ANDROID) return path

	const normalized = path.replace(/\\/g, '/')
	const segments = normalized.split('/').filter(Boolean)

	if (segments.length <= 2) return segments.join('/')

	return segments.slice(-2).join('/')
}
