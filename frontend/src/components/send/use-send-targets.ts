import { useEffect, useMemo } from 'react'
import { isPairedDeviceActive, type PairedDevice } from '@/lib/pairing-api'
import { IS_NEARBY_CAPABLE } from '@/lib/platform'
import { listen } from '@/lib/platform-api'
import { startNearbyListeners, useNearbyStore } from '@/store/nearby-store'

export type SendTarget =
	| { kind: 'paired'; endpointId: string }
	| { kind: 'nearby'; endpointId: string }

export type TargetRow = {
	target: SendTarget
	name: string
	deviceType: string | null
	status: 'online' | 'offline' | 'nearby'
	available: boolean
	/** When this device last sent to it, if ever. */
	lastSentAt?: number
}

export type TargetSort = 'recent' | 'name'

export function sameTarget(a: SendTarget | null, b: SendTarget | null) {
	return !!a && !!b && a.kind === b.kind && a.endpointId === b.endpointId
}

/**
 * One "Devices" list: paired devices and identified nearby ones. Sorted by
 * last send (never-sent last, by name) or by name. Presence doesn't move a
 * row: offline ones stay in place, dimmed.
 */
export function useSendTargets(
	pairedDevices: PairedDevice[],
	active: boolean,
	lastSent: Record<string, number> = {},
	sort: TargetSort = 'recent'
) {
	const nearbyDevices = useNearbyStore((s) => s.devices)
	const hydrateNearby = useNearbyStore((s) => s.hydrate)

	useEffect(() => {
		if (!IS_NEARBY_CAPABLE || !active) return
		let disposed = false
		const stops: (() => void)[] = []
		void hydrateNearby()
		void startNearbyListeners().then((stop) =>
			disposed ? stop() : stops.push(stop)
		)
		void listen('device-paired', () => void hydrateNearby()).then((stop) =>
			disposed ? stop() : stops.push(stop)
		)
		return () => {
			disposed = true
			for (const stop of stops) stop()
		}
	}, [active, hydrateNearby])

	return useMemo<TargetRow[]>(() => {
		const pairedIds = new Set(
			pairedDevices.map((d) => d.endpoint_id.toLowerCase())
		)
		const rows: TargetRow[] = pairedDevices.map((device) => {
			const usable = isPairedDeviceActive(device) && device.online
			return {
				target: { kind: 'paired', endpointId: device.endpoint_id },
				name: device.display_name,
				deviceType: device.device_type,
				status: usable ? 'online' : 'offline',
				available: usable,
				lastSentAt: lastSent[device.endpoint_id.toLowerCase()],
			}
		})
		for (const device of nearbyDevices) {
			if (
				!device.identified ||
				pairedIds.has(device.endpointId.toLowerCase())
			) {
				continue
			}
			rows.push({
				target: { kind: 'nearby', endpointId: device.endpointId },
				name: device.displayName ?? device.fingerprint,
				deviceType: device.deviceType,
				status: 'nearby',
				available: true,
				lastSentAt: lastSent[device.endpointId.toLowerCase()],
			})
		}
		return rows.sort((a, b) => {
			if (sort === 'recent') {
				const diff = (b.lastSentAt ?? 0) - (a.lastSentAt ?? 0)
				if (diff !== 0) return diff
			}
			return a.name.localeCompare(b.name)
		})
	}, [pairedDevices, nearbyDevices, lastSent, sort])
}
