import { useCallback, useEffect, useRef, useState } from 'react'
import { useBlocker, useLocation } from 'react-router-dom'
import { useTranslation } from '../../../i18n'
import { whenHydrated } from '../../../lib/persist-hydration'
import { shouldWarnDiscoveryChange } from '../../../lib/discovery-change-warning'
import { getRelayChangeWarningType } from '../../../lib/relay-change-warning'
import { buildRelayConfigArg } from '../../../lib/relay-config'
import { getDiscoveryConfigArg } from '../../../lib/discovery'
import { reconfigureNodeRelay } from '../../../lib/pairing-api'
import { useAppSettingStore } from '../../../store/app-setting'
import { useNodeCapability } from '../../../hooks/useNodeCapability'
import { IS_PAIRING_CAPABLE } from '@/lib/platform'
import {
	AlertDialog,
	AlertDialogContent,
	AlertDialogDescription,
	AlertDialogFooter,
	AlertDialogHeader,
	AlertDialogTitle,
} from '../../ui/alert-dialog'
import { Button } from '../../ui/button'

/**
 * Pushes the current network settings to the device node.
 *
 * `resolveOnly` turns off publishing for the modes that have such a switch.
 * Discovery does not need this device to publish: the other side answers
 * lookups itself. Only the pkarr mode can currently be told to stop, by
 * omitting the relay URL (`buildDiscoveryConfigArg` already does that for a
 * blank `pkarrRelayUrl`); the Nostr lookup has no resolve-only builder yet.
 */
function syncNodeNetworkSettings(
	args: {
		relayMode: 'default' | 'custom' | 'disabled'
		relayUrls: string[]
		relayAuthToken: string
		relayFallback: 'strict' | 'public'
	},
	resolveOnly: boolean
) {
	const discovery = { ...getDiscoveryConfigArg() }
	if (resolveOnly && discovery.mode === 'custom') {
		discovery.pkarr_relay_url = null
		discovery.dns_origin = null
	}
	return reconfigureNodeRelay(buildRelayConfigArg(args), discovery).catch(
		(error) => {
			console.warn(
				'Failed to reconfigure device node network settings:',
				error
			)
		}
	)
}

/**
 * How long an edit must settle before it is pushed to the device node, so
 * typing a URL does not rebuild the endpoint on every keystroke.
 */
const SYNC_DEBOUNCE_MS = 800

function sameStringList(a: string[], b: string[]): boolean {
	if (a.length !== b.length) return false
	return a.every((value, index) => value === b[index])
}

// Lives in RootLayout, above the settings route, so it stays mounted across the
// navigation that unmounts SettingLayout. That lifetime is load-bearing: the
// exit effect below is what applies silent network edits (URL/token/relay-list)
// to the device node, and while this guard lived inside the settings route the
// unmount won before the effect could run, so those edits only reached the node
// on restart. It still warns when the user leaves settings after switching
// relays or discovery away from automatic, even if they wandered through other
// tabs first.
export function RelayChangeGuard() {
	const { t } = useTranslation()
	const location = useLocation()
	const relayMode = useAppSettingStore((s) => s.relayMode)
	const relayUrls = useAppSettingStore((s) => s.relayUrls)
	const relayAuthToken = useAppSettingStore((s) => s.relayAuthToken)
	const relayFallback = useAppSettingStore((s) => s.relayFallback)
	const discoveryMode = useAppSettingStore((s) => s.discoveryMode)
	const pkarrRelayUrl = useAppSettingStore((s) => s.pkarrRelayUrl)
	const dnsOrigin = useAppSettingStore((s) => s.dnsOrigin)
	const nostrRelays = useAppSettingStore((s) => s.nostrRelays)
	const { isNodeReady } = useNodeCapability()

	const inSettings = location.pathname.startsWith('/settings')
	// Persisted settings load asynchronously (Tauri store). Until this flips the
	// store holds defaults, not what the user saved, so the guard neither warns
	// nor syncs; the snapshot is taken on the first render after hydration.
	const [hydrated, setHydrated] = useState(() =>
		useAppSettingStore.persist.hasHydrated()
	)
	useEffect(() => {
		if (hydrated) return
		let active = true
		void whenHydrated(useAppSettingStore.persist).then(() => {
			if (active) setHydrated(true)
		})
		return () => {
			active = false
		}
	}, [hydrated])

	// Snapshot of network settings when the user entered settings (or when the
	// store finished loading, if they were already there). Comparing against
	// this means we only warn/sync on an actual change.
	const initialRelayModeRef = useRef(relayMode)
	const initialRelayFallbackRef = useRef(relayFallback)
	const initialRelayUrlsRef = useRef(relayUrls)
	const initialRelayAuthTokenRef = useRef(relayAuthToken)
	const initialDiscoveryModeRef = useRef(discoveryMode)
	const initialPkarrRelayUrlRef = useRef(pkarrRelayUrl)
	const initialDnsOriginRef = useRef(dnsOrigin)
	const initialNostrRelaysRef = useRef(nostrRelays)
	const wasInSettingsRef = useRef(inSettings)
	// Mirrors `inSettings` for the debounce effect's cleanup, which cannot call
	// an effect body: it runs after the route has already changed.
	const leavingSettingsRef = useRef(false)
	// Set by the warning dialog's "continue": that path syncs explicitly.
	const didSyncOnLeaveRef = useRef(false)

	const relayWarningType = getRelayChangeWarningType({
		initialMode: initialRelayModeRef.current,
		initialFallback: initialRelayFallbackRef.current,
		currentMode: relayMode,
		currentFallback: relayFallback,
	})

	const discoveryWarning = shouldWarnDiscoveryChange({
		initialMode: initialDiscoveryModeRef.current,
		currentMode: discoveryMode,
	})

	const networkSettingsChanged =
		relayMode !== initialRelayModeRef.current ||
		relayFallback !== initialRelayFallbackRef.current ||
		!sameStringList(relayUrls, initialRelayUrlsRef.current) ||
		relayAuthToken !== initialRelayAuthTokenRef.current ||
		discoveryMode !== initialDiscoveryModeRef.current ||
		pkarrRelayUrl.trim() !== initialPkarrRelayUrlRef.current.trim() ||
		dnsOrigin.trim() !== initialDnsOriginRef.current.trim() ||
		// Editing relays while already on Nostr must reach the node too, not
		// just switching into the mode.
		!sameStringList(nostrRelays, initialNostrRelaysRef.current)

	const shouldSyncNode =
		IS_PAIRING_CAPABLE && isNodeReady && networkSettingsChanged


	// Mirrored for the timer's fire path and the cleanup, both of which run
	// outside this render.
	leavingSettingsRef.current = !inSettings

	const entrySnapshot = useCallback(() => {
		initialRelayModeRef.current = relayMode
		initialRelayFallbackRef.current = relayFallback
		initialRelayUrlsRef.current = relayUrls
		initialRelayAuthTokenRef.current = relayAuthToken
		initialDiscoveryModeRef.current = discoveryMode
		initialPkarrRelayUrlRef.current = pkarrRelayUrl
		initialDnsOriginRef.current = dnsOrigin
		initialNostrRelaysRef.current = nostrRelays
	}, [
		relayMode,
		relayFallback,
		relayUrls,
		relayAuthToken,
		discoveryMode,
		pkarrRelayUrl,
		dnsOrigin,
		nostrRelays,
	])

	// Snapshot on entry so warnings and the exit sync compare against what the
	// user found when they opened Settings, not against app startup.
	//
	// The snapshot is never refreshed by a later render, so an edit made right
	// after entering is not mistaken for the starting value. Persisted settings
	// load asynchronously, though, so a visit that starts before hydration
	// completes takes its snapshot on the hydration render instead — the single
	// time a render may replace it.
	useEffect(() => {
		const wasInSettings = wasInSettingsRef.current
		wasInSettingsRef.current = inSettings
		if (!inSettings || !hydrated) return
		if (wasInSettings) return
		entrySnapshot()
	}, [inSettings, hydrated, entrySnapshot])

	// The app mounted straight into Settings (a reload on that route), so the
	// effect above sees `wasInSettings` already true. Take the entry snapshot
	// here instead, once the store is actually hydrated.
	const hydratedOnVisitRef = useRef(false)
	useEffect(() => {
		if (!inSettings || !hydrated) return
		if (hydratedOnVisitRef.current) return
		hydratedOnVisitRef.current = true
		entrySnapshot()
	}, [inSettings, hydrated, entrySnapshot])

	const blocker = useBlocker(
		useCallback(
			({
				currentLocation,
				nextLocation,
			}: {
				currentLocation: { pathname: string }
				nextLocation: { pathname: string }
			}) => {
				// This guard now outlives the settings route, and the entry
				// snapshot is refreshed without a re-render. Decide from the refs
				// at navigation time: a render-time boolean would keep the value
				// from before the snapshot was taken and could warn (or block) on
				// a visit that changed nothing.
				const warns =
					getRelayChangeWarningType({
						initialMode: initialRelayModeRef.current,
						initialFallback: initialRelayFallbackRef.current,
						currentMode: relayMode,
						currentFallback: relayFallback,
					}) !== null ||
					shouldWarnDiscoveryChange({
						initialMode: initialDiscoveryModeRef.current,
						currentMode: discoveryMode,
					})
				return (
					warns &&
					// Only navigations out of settings are ours to block; a stale
					// snapshot must not wedge navigation anywhere else.
					currentLocation.pathname.startsWith('/settings') &&
					!nextLocation.pathname.startsWith('/settings')
				)
			},
			[relayMode, relayFallback, discoveryMode]
		)
	)

	const isLeaveDialogOpen = blocker.state === 'blocked'

	const cancelLeave = () => {
		if (blocker.state === 'blocked') blocker.reset()
	}

	const confirmLeave = () => {
		if (blocker.state === 'blocked') {
			didSyncOnLeaveRef.current = true
			blocker.proceed()
			if (IS_PAIRING_CAPABLE && isNodeReady) {
				void syncNodeNetworkSettings(
					{
						relayMode,
						relayUrls,
						relayAuthToken,
						relayFallback,
					},
					// Leaving through the warning is the only case where the
					// change was confirmed: switch custom discovery on.
					false
				)
			}
		}
	}

	// Push the new config to the device node a beat after an edit settles.
	//
	// Running it while Settings is open keeps a relay edit applied even if the
	// user navigates away before the debounce fires (the cleanup flushes it).
	// Leaving with a pending warning is the one exception: the dialog decides,
	// and `confirmLeave` syncs explicitly.
	//
	// Every input the sync reads is in the dependency list, or a failed attempt
	// would wedge the sync: when the backend rejects an intermediate URL the
	// state change to the corrected URL must re-run this effect, even though
	// `shouldSyncNode` is still true.
	useEffect(() => {
		if (!shouldSyncNode) return
		if (!inSettings && (relayWarningType !== null || discoveryWarning)) return
		// Read inside the callbacks, and listed below: the sync sends discovery
		// settings too, so a discovery edit — or a correction after a rejected
		// intermediate URL — must restart the debounce.
		void discoveryMode
		void pkarrRelayUrl
		void dnsOrigin
		void nostrRelays

		// Not confirmed by the dialog: an unconfirmed switch to custom
		// discovery stays resolve-only, as the warning promises.
		const sync = () =>
			syncNodeNetworkSettings(
				{
					relayMode,
					relayUrls,
					relayAuthToken,
					relayFallback,
				},
				true
			)

		let cancelled = false
		const id = window.setTimeout(() => {
			if (!cancelled) void sync()
		}, SYNC_DEBOUNCE_MS)
		return () => {
			cancelled = true
			window.clearTimeout(id)
			// Navigating out of Settings before the timer fires: apply the edit
			// now rather than dropping it. `confirmLeave` already synced in that
			// case, so the flag stops a duplicate.
			if (leavingSettingsRef.current && !didSyncOnLeaveRef.current) {
				void sync()
			}
			didSyncOnLeaveRef.current = false
		}
	}, [
		inSettings,
		shouldSyncNode,
		relayWarningType,
		discoveryWarning,
		relayMode,
		relayUrls,
		relayAuthToken,
		relayFallback,
		discoveryMode,
		pkarrRelayUrl,
		dnsOrigin,
		nostrRelays,
	])

	const dialogTitle = (() => {
		if (relayWarningType === 'disabled') {
			return t('settings.network.relay.confirmDisableTitle')
		}
		if (relayWarningType === 'custom') {
			return t('settings.network.relay.confirmCustomTitle')
		}
		if (discoveryMode === 'nostr') {
			return t('settings.network.discovery.confirmNostrTitle')
		}
		return t('settings.network.discovery.confirmCustomTitle')
	})()

	const dialogDescription = (() => {
		const parts: string[] = []
		if (relayWarningType === 'disabled') {
			parts.push(t('settings.network.relay.confirmDisableDescription'))
		} else if (relayWarningType === 'custom') {
			parts.push(t('settings.network.relay.confirmCustomDescriptionWithPolicy'))
		}
		if (discoveryWarning) {
			parts.push(
				discoveryMode === 'nostr'
					? t('settings.network.discovery.confirmNostrDescription')
					: t('settings.network.discovery.confirmCustomDescription')
			)
		}
		return parts
	})()

	return (
		<AlertDialog
			open={isLeaveDialogOpen}
			onOpenChange={(open) => {
				if (!open) cancelLeave()
			}}
		>
			<AlertDialogContent>
				<AlertDialogHeader>
					<AlertDialogTitle>{dialogTitle}</AlertDialogTitle>
					<AlertDialogDescription>
						{dialogDescription.map((part, index) => (
							<span key={part}>
								{index > 0 ? (
									<>
										<br />
										<br />
									</>
								) : null}
								{part}
							</span>
						))}
						{IS_PAIRING_CAPABLE && isNodeReady ? (
							<>
								<br />
								<br />
								{t('common:settings.devices.relayChangePairedHint')}
							</>
						) : null}
					</AlertDialogDescription>
				</AlertDialogHeader>
				<AlertDialogFooter>
					<Button variant="secondary" size="sm" onClick={cancelLeave}>
						{t('common:cancel')}
					</Button>
					<Button size="sm" onClick={confirmLeave}>
						{relayWarningType !== null
							? t('settings.network.relay.confirmContinue')
							: t('settings.network.discovery.confirmContinue')}
					</Button>
				</AlertDialogFooter>
			</AlertDialogContent>
		</AlertDialog>
	)
}
