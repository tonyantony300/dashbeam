// The App Sandbox points HOME at the app's container, so a sandboxed Mac App
// Store build sees Downloads as ~/Library/Containers/<id>/Data/Downloads. That
// is only a symlink to the real ~/Downloads, which the downloads entitlement
// lets the app use directly, and the real path is the one worth showing.
const CONTAINER_DOWNLOADS =
	/^(\/Users\/[^/]+)\/Library\/Containers\/[^/]+\/Data\/Downloads\/?$/

export function unsandboxDownloadsPath(path: string): string {
	const match = CONTAINER_DOWNLOADS.exec(path)
	return match ? `${match[1]}/Downloads` : path
}
