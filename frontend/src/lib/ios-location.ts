// iOS hands out paths deep inside app and File Provider containers, e.g.
// /private/var/mobile/Containers/Shared/AppGroup/<uuid>/File Provider Storage/Download.
// There is no API for the names the Files app shows, so this approximates
// them: the app's own Documents folder and the Files app's local storage are
// "On My iPhone" (also on iPad, rather than guessing the device), iCloud Drive
// is named, and anything else in a container loses the part up to the
// container id, which means nothing to users.

export type IosLocationContext = {
	/** The app's Documents folder, as resolved this launch; null if unknown. */
	documentsPath: string | null
	/** "On My iPhone". */
	onMyDevice: string
	appName: string
	iCloudDrive: string
}

/**
 * Where File Provider extensions keep files by default, the Files app's local
 * storage among them. A third-party provider using the same layout would also
 * be named "On My iPhone"; nothing in the path tells them apart.
 */
const LOCAL_STORAGE =
	/\/Containers\/Shared\/AppGroup\/[^/]+\/File Provider Storage(?:\/(.*))?$/
const ICLOUD_DRIVE = /\/Mobile Documents\/com~apple~CloudDocs(?:\/(.*))?$/
/** Everything after the id of the container (app, app group, ...) a path is in. */
const IN_CONTAINER =
	/\/Containers\/(?:[^/]+\/)+?[0-9A-Fa-f]{8}-(?:[0-9A-Fa-f]{4}-){3}[0-9A-Fa-f]{12}\/(.+)$/

const SEPARATOR = ' › '

function segments(rest: string | undefined): string[] {
	return (rest ?? '').split('/').filter(Boolean)
}

/** A plain path: no `file://`, percent-decoding, trailing slash or `/private`. */
function normalize(path: string): string {
	let normalized = path.trim().replace(/^file:\/\//, '')
	try {
		normalized = decodeURIComponent(normalized)
	} catch {
		// Not percent-encoded after all; use it as is.
	}
	return normalized.replace(/\/+$/, '').replace(/^\/private(?=\/var\/)/, '')
}

export function formatIosLocation(
	path: string,
	context: IosLocationContext
): string {
	const normalized = normalize(path)

	const documents = context.documentsPath
		? normalize(context.documentsPath)
		: null
	if (
		documents &&
		(normalized === documents || normalized.startsWith(`${documents}/`))
	) {
		return [
			context.onMyDevice,
			context.appName,
			...segments(normalized.slice(documents.length)),
		].join(SEPARATOR)
	}

	const local = LOCAL_STORAGE.exec(normalized)
	if (local) {
		return [context.onMyDevice, ...segments(local[1])].join(SEPARATOR)
	}

	const iCloud = ICLOUD_DRIVE.exec(normalized)
	if (iCloud) {
		return [context.iCloudDrive, ...segments(iCloud[1])].join(SEPARATOR)
	}

	const contained = IN_CONTAINER.exec(normalized)
	if (contained) return segments(contained[1]).join(SEPARATOR)

	return normalized
}
