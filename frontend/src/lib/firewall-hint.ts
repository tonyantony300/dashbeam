import type { PeerProgress } from './transfer-events.js'

/** How long a recipient can sit on the relay before the app says so. */
export const RELAY_GRACE_MS = 5000

export const FIREWALL_HELP_URL =
	'https://github.com/tonyantony300/dashbeam/blob/main/docs/troubleshooting.md#windows-firewall'

/** Connections start on the relay and usually go direct within seconds. */
export const isStuckOnRelay = (peer: PeerProgress | undefined, now: number) =>
	peer?.state === 'sending' &&
	peer.relaySince !== undefined &&
	now - peer.relaySince >= RELAY_GRACE_MS

/**
 * Windows Firewall can block LAN traffic while the relay still works, so a
 * peer that mDNS sees on this network but that never leaves the relay points
 * at the firewall. Shown until the viewer dismisses it.
 */
export function shouldShowFirewallHint({
	isWindows,
	dismissed,
	nearbyIds,
	peers,
	now,
}: {
	isWindows: boolean
	dismissed: boolean
	nearbyIds: ReadonlySet<string>
	peers: readonly PeerProgress[]
	now: number
}): boolean {
	if (!isWindows || dismissed) return false
	return peers.some(
		(p) => nearbyIds.has(p.endpointId) && isStuckOnRelay(p, now)
	)
}
