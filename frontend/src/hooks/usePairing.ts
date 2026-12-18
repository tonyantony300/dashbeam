import { useCallback, useEffect, useRef, useState } from 'react'
import { listen } from '@/lib/platform-api'
import { IS_MOBILE, IS_PAIRING_CAPABLE } from '@/lib/platform'
import {
	forgetPairedDevice,
	joinPairing,
	renamePairedDevice,
	setDeviceDisplayName,
	startPairingHost,
	stopPairingHost,
	trustPairedDevice,
	type DeviceUnpairedPayload,
} from '@/lib/pairing-api'
import { useTranslation } from '../i18n/react-i18next-compat'
import { toastManager } from '../components/ui/toast'
import { useNodeCapability } from './useNodeCapability'
import {
	applyPresencePatch,
	usePairedDeviceEvents,
} from './usePairedDeviceEvents'
import { usePairingDataStore } from '@/store/pairing-data-store'
import { holdScreenOn } from './use-keep-screen-on'

const PAIRING_HOST_TTL_SECS = 180

/**
 * A peer joined through this device's pairing host, which the backend then
 * closes. A join or Nearby pairing emits the same event but leaves it open.
 */
function isHostPairing(payload: unknown): boolean {
	try {
		const value: unknown =
			typeof payload === 'string' ? JSON.parse(payload) : payload
		return (value as { via?: unknown } | null)?.via === 'host'
	} catch {
		return false
	}
}

interface HostHold {
	release: () => void
	timer: number
	stops: (() => void)[]
}

// The host stays open in the backend after the settings page unmounts, so its
// screen-on hold and the listeners that end it live here, not in the page.
let hostHold: HostHold | null = null

function endHostHold() {
	const hold = hostHold
	if (!hold) return
	hostHold = null
	window.clearTimeout(hold.timer)
	for (const stop of hold.stops) stop()
	hold.release()
}

function startHostHold() {
	endHostHold()
	if (!IS_MOBILE) return
	const hold: HostHold = {
		release: holdScreenOn(),
		// Backstop in case the expiry event never arrives.
		timer: window.setTimeout(endHostHold, PAIRING_HOST_TTL_SECS * 1000),
		stops: [],
	}
	hostHold = hold
	const endOn = async (event: string, ends: (payload: unknown) => boolean) => {
		const stop = await listen(event, (e: { payload: unknown }) => {
			if (ends(e.payload)) endHostHold()
		})
		if (hostHold === hold) hold.stops.push(stop)
		else stop()
	}
	void endOn('device-paired', isHostPairing)
	void endOn('pairing-host-expired', () => true)
}

export function usePairing() {
	const { t } = useTranslation()
	const devices = usePairingDataStore((s) => s.devices)
	const thisDevice = usePairingDataStore((s) => s.thisDevice)
	const pairingCode = usePairingDataStore((s) => s.pairingCode)
	const hasHydrated = usePairingDataStore((s) => s.hasHydrated)
	const setDevices = usePairingDataStore((s) => s.setDevices)
	const setThisDevice = usePairingDataStore((s) => s.setThisDevice)
	const hydrate = usePairingDataStore((s) => s.hydrate)

	const [pairingTicket, setPairingTicket] = useState<string | null>(null)
	const [hostExpiresIn, setHostExpiresIn] = useState<number | null>(null)
	const [isJoining, setIsJoining] = useState(false)
	const [isLoading, setIsLoading] = useState(false)
	// Incremented each time a peer joins while this device is hosting a
	// pairing window, so the UI can close the QR dialog and confirm success.
	const [hostPairedCount, setHostPairedCount] = useState(0)
	const pairingTicketRef = useRef<string | null>(null)
	const { isNodeReady, isNodeStatusPending, nodeStatus, hasResolved } =
		useNodeCapability()

	useEffect(() => {
		pairingTicketRef.current = pairingTicket
	}, [pairingTicket])

	const refreshDevices = useCallback(async () => {
		await hydrate()
	}, [hydrate])

	const refreshThisDevice = useCallback(async () => {
		await hydrate()
	}, [hydrate])

	useEffect(() => {
		if (!hasResolved) return
		void hydrate()
	}, [hasResolved, hydrate])

	useEffect(() => {
		if (!IS_PAIRING_CAPABLE) return

		let disposed = false
		let unlistenPaired: (() => void) | undefined
		let unlistenExpired: (() => void) | undefined

		const setup = async () => {
			const pairedUnlisten = await listen(
				'device-paired',
				(e: { payload: unknown }) => {
					// The backend closes the pairing host once a peer completes the
					// handshake, so the ticket is no longer valid.
					if (pairingTicketRef.current != null && isHostPairing(e.payload)) {
						setPairingTicket(null)
						setHostExpiresIn(null)
						setHostPairedCount((count) => count + 1)
					}
					void hydrate()
				}
			)
			if (disposed) {
				pairedUnlisten()
			} else {
				unlistenPaired = pairedUnlisten
			}

			const expiredUnlisten = await listen('pairing-host-expired', () => {
				setPairingTicket(null)
				setHostExpiresIn(null)
				toastManager.add({
					title: t('common:settings.devices.hostClosedToast'),
					type: 'default',
				})
			})
			if (disposed) {
				expiredUnlisten()
			} else {
				unlistenExpired = expiredUnlisten
			}
		}

		void setup()

		return () => {
			disposed = true
			unlistenPaired?.()
			unlistenExpired?.()
		}
	}, [hydrate, t])

	usePairedDeviceEvents({
		onPresence: useCallback(
			(payload) => {
				applyPresencePatch(setDevices, payload)
			},
			[setDevices]
		),
		onUnpaired: useCallback(
			(payload: DeviceUnpairedPayload) => {
				if (payload.reason === 'remote') {
					toastManager.add({
						title: t('common:settings.devices.deviceUnpairedToast', {
							name:
								payload.display_name ??
								t('common:sender.pairedDevices.unknownPeer'),
						}),
						type: 'warning',
					})
				}
			},
			[t]
		),
		onRefresh: refreshDevices,
	})

	useEffect(() => {
		if (hostExpiresIn == null || hostExpiresIn <= 0) return

		const timer = window.setInterval(() => {
			setHostExpiresIn((prev) => {
				if (prev == null || prev <= 1) {
					window.clearInterval(timer)
					return null
				}
				return prev - 1
			})
		}, 1000)

		return () => window.clearInterval(timer)
	}, [hostExpiresIn])

	const openHostPairing = useCallback(async () => {
		if (!IS_PAIRING_CAPABLE || !isNodeReady) return null
		setIsLoading(true)
		try {
			const ticket = await startPairingHost({ ttlSecs: PAIRING_HOST_TTL_SECS })
			setPairingTicket(ticket)
			setHostExpiresIn(PAIRING_HOST_TTL_SECS)
			startHostHold()
			toastManager.add({
				title: t('common:settings.devices.hostOpenedToast', {
					seconds: PAIRING_HOST_TTL_SECS,
				}),
				type: 'default',
			})
			return ticket
		} finally {
			setIsLoading(false)
		}
	}, [isNodeReady, t])

	const closeHostPairing = useCallback(async () => {
		setPairingTicket(null)
		setHostExpiresIn(null)
		endHostHold()
		await stopPairingHost()
	}, [])

	const join = useCallback(
		async (ticket: string) => {
			// Throw rather than resolve, so callers don't report a pairing that
			// was never attempted.
			if (!IS_PAIRING_CAPABLE || !isNodeReady) {
				throw new Error('Pairing node is not ready')
			}
			setIsJoining(true)
			const release = holdScreenOn()
			try {
				await joinPairing(ticket.trim())
				await hydrate()
			} finally {
				release()
				setIsJoining(false)
			}
		},
		[isNodeReady, hydrate]
	)

	const forget = useCallback(
		async (endpointId: string) => {
			await forgetPairedDevice(endpointId)
			await hydrate()
		},
		[hydrate]
	)

	const renameThisDevice = useCallback(
		async (displayName: string) => {
			const updated = await setDeviceDisplayName(displayName)
			if (updated) setThisDevice(updated)
			return updated
		},
		[setThisDevice]
	)

	const renameDevice = useCallback(
		async (endpointId: string, displayName: string) => {
			const updated = await renamePairedDevice(endpointId, displayName)
			await hydrate()
			return updated
		},
		[hydrate]
	)

	const trustDevice = useCallback(
		async (endpointId: string, trust: boolean) => {
			const apply = (value: boolean) =>
				setDevices((prev) =>
					prev.map((entry) =>
						entry.endpoint_id === endpointId
							? { ...entry, trusted: value }
							: entry
					)
				)

			// Paint first: a full refetch per toggle leaves the switch showing the
			// old value for a round trip.
			apply(trust)
			try {
				await trustPairedDevice(endpointId, trust)
			} catch (error) {
				apply(!trust)
				throw error
			}
		},
		[setDevices]
	)

	const isPairingDataPending =
		IS_PAIRING_CAPABLE && (isNodeStatusPending || (isNodeReady && !hasHydrated))

	return {
		devices,
		thisDevice,
		pairingCode,
		pairingTicket,
		hostExpiresIn,
		isJoining,
		isLoading,
		hostPairedCount,
		isNodeReady,
		isNodeStatusPending,
		isPairingDataPending,
		hasHydrated,
		nodeStatus,
		refreshDevices,
		refreshThisDevice,
		openHostPairing,
		closeHostPairing,
		join,
		forget,
		renameThisDevice,
		renameDevice,
		trustDevice,
	}
}
