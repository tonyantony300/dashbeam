import { useEffect, useMemo } from 'react'
import { getPairedSendCounts } from '@/lib/paired-send-counts'
import {
	isPairedDeviceActive,
	type PairedDevice,
	sortPairedDevicesForList,
} from '@/lib/pairing-api'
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
}

export function sameTarget(a: SendTarget | null, b: SendTarget | null) {
	return !!a && !!b && a.kind === b.kind && a.endpointId === b.endpointId
}

/** Paired devices first (online, then most used), then unpaired nearby ones. */
export function useSendTargets(pairedDevices: PairedDevice[], active: boolean) {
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
		const sorted = sortPairedDevicesForList(
			pairedDevices,
			getPairedSendCounts()
		)
		const pairedIds = new Set(sorted.map((d) => d.endpoint_id.toLowerCase()))
		const rows: TargetRow[] = sorted.map((device) => {
			const usable = isPairedDeviceActive(device) && device.online
			return {
				target: { kind: 'paired', endpointId: device.endpoint_id },
				name: device.display_name,
				deviceType: device.device_type,
				status: usable ? 'online' : 'offline',
				available: usable,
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
			})
		}
		return rows
	}, [pairedDevices, nearbyDevices])
}
