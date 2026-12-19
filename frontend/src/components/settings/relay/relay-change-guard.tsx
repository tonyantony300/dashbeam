import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { useBlocker, useLocation } from 'react-router-dom'
import { IS_PAIRING_CAPABLE } from '@/lib/platform'
import { useNodeCapability } from '../../../hooks/useNodeCapability'
import { useTranslation } from '../../../i18n'
import { shouldWarnDiscoveryChange } from '../../../lib/discovery-change-warning'
import { buildDiscoveryConfigArg } from '../../../lib/discovery-config'
import { reconfigureNodeRelay } from '../../../lib/pairing-api'
import { whenHydrated } from '../../../lib/persist-hydration'
import type {
	NetworkSettingsSnapshot,
	SerialSyncQueue,
} from '../../../lib/relay-change-sync'
import {
	canSyncNetworkSettings,
	createSerialSyncQueue,
	hasUnappliedNetworkChanges,
	sameNetworkSettings,
	seedAppliedSnapshot,
	shouldFlushOnLeave,
} from '../../../lib/relay-change-sync'
import { getRelayChangeWarningType } from '../../../lib/relay-change-warning'
import { buildRelayConfigArg } from '../../../lib/relay-config'
import { useAppSettingStore } from '../../../store/app-setting'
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
 * Pushes a network-settings snapshot to the device node.
 *
 * The discovery config goes out exactly as the snapshot holds it. A custom
 * mode needs its pkarr URL and the backend rejects the request without one,
 * so the caller decides *when* to sync (see `canSyncNetworkSettings`) rather
 * than stripping fields out of a valid configuration here.
 *
 * Resolves `true` only when the node accepted the configuration, so the caller
 * can record it as the last one applied.
 */
async function syncNodeNetworkSettings(
	settings: NetworkSettingsSnapshot
): Promise<boolean> {
	try {
		await reconfigureNodeRelay(
			buildRelayConfigArg(settings),
			buildDiscoveryConfigArg(settings)
		)
		return true
	} catch (error) {
		console.warn('Failed to reconfigure device node network settings:', error)
		return false
	}
}

/**
 * How long an edit must settle before it is pushed to the device node, so
 * typing a URL does not rebuild the endpoint on every keystroke.
 */
const SYNC_DEBOUNCE_MS = 800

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
	const relayMode = useAppSettingStore((s) => s.networkDraft.relayMode)
	const relayUrls = useAppSettingStore((s) => s.networkDraft.relayUrls)
	const relayAuthToken = useAppSettingStore(
		(s) => s.networkDraft.relayAuthToken
	)
	const relayFallback = useAppSettingStore((s) => s.networkDraft.relayFallback)
	const discoveryMode = useAppSettingStore((s) => s.networkDraft.discoveryMode)
	const pkarrRelayUrl = useAppSettingStore((s) => s.networkDraft.pkarrRelayUrl)
	const dnsOrigin = useAppSettingStore((s) => s.networkDraft.dnsOrigin)
	const nostrRelays = useAppSettingStore((s) => s.networkDraft.nostrRelays)
	const committedNetworkSettings = useAppSettingStore(
		(s) => s.committedNetworkSettings
	)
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

	// Snapshot of committed network settings when the user entered settings (or
	// when the store finished loading, if they were already there). Comparing
	// against this means we only warn/sync on an actual change made during the
	// visit; the accepted baseline for the node comes from committed state too.
	const initialRelayModeRef = useRef(committedNetworkSettings.relayMode)
	const initialRelayFallbackRef = useRef(committedNetworkSettings.relayFallback)
	const initialRelayUrlsRef = useRef(committedNetworkSettings.relayUrls)
	const initialRelayAuthTokenRef = useRef(
		committedNetworkSettings.relayAuthToken
	)
	const initialDiscoveryModeRef = useRef(committedNetworkSettings.discoveryMode)
	const initialPkarrRelayUrlRef = useRef(committedNetworkSettings.pkarrRelayUrl)
	const initialDnsOriginRef = useRef(committedNetworkSettings.dnsOrigin)
	const initialNostrRelaysRef = useRef(committedNetworkSettings.nostrRelays)
	const wasInSettingsRef = useRef(inSettings)
	// Mirrors `inSettings` for the debounce effect's cleanup, which cannot call
	// an effect body: it runs after the route has already changed.
	const leavingSettingsRef = useRef(false)
	// Set by the warning dialog's "continue": that path syncs explicitly, so the
	// flush that runs while leaving must not repeat it. Cleared by every
	// debounce run that registers no cleanup, or it would survive until the
	// next visit and swallow that visit's first exit flush.
	const didSyncOnLeaveRef = useRef(false)
	// The snapshot the leave dialog is waiting for the node to accept. Cleared
	// on acceptance, rejection, or cancel so a rejected change stays retryable
	// and never commits or navigates.
	const pendingConfirmRef = useRef<NetworkSettingsSnapshot | null>(null)
	const [isConfirming, setIsConfirming] = useState(false)
	const blockerRef = useRef<{ proceed: () => void } | null>(null)
	const committedSnapshot = useMemo<NetworkSettingsSnapshot>(
		() => ({
			relayMode: committedNetworkSettings.relayMode,
			relayUrls: committedNetworkSettings.relayUrls,
			relayAuthToken: committedNetworkSettings.relayAuthToken,
			relayFallback: committedNetworkSettings.relayFallback,
			discoveryMode: committedNetworkSettings.discoveryMode,
			pkarrRelayUrl: committedNetworkSettings.pkarrRelayUrl,
			dnsOrigin: committedNetworkSettings.dnsOrigin,
			nostrRelays: committedNetworkSettings.nostrRelays,
		}),
		[committedNetworkSettings]
	)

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

	// What the user sees now, ready to compare and to send.
	const currentSettings = useMemo<NetworkSettingsSnapshot>(
		() => ({
			relayMode,
			relayUrls,
			relayAuthToken,
			relayFallback,
			discoveryMode,
			pkarrRelayUrl,
			dnsOrigin,
			nostrRelays,
		}),
		[
			relayMode,
			relayUrls,
			relayAuthToken,
			relayFallback,
			discoveryMode,
			pkarrRelayUrl,
			dnsOrigin,
			nostrRelays,
		]
	)

	// The last configuration the node accepted. Separate from the entry
	// snapshot above: the debounce can apply an intermediate value, and
	// restoring the entry value must still reach the node or it keeps the
	// intermediate one. Seeded once, when Settings first opens on the hydrated
	// store, and then advanced only by a sync the node accepted.
	const appliedSnapshotRef = useRef<NetworkSettingsSnapshot | null>(null)
	// Bumped whenever the node accepts a configuration, so the debounce picks
	// up a change the user made while that request was in flight.
	const [appliedVersion, setAppliedVersion] = useState(0)
	// What the user sees now, for the queue's staleness check, which runs long
	// after the render that sent the request.
	const liveSettingsRef = useRef<NetworkSettingsSnapshot | null>(null)
	liveSettingsRef.current = currentSettings

	// One request at a time, and every accepted configuration is recorded.
	// A request number could not tell which configuration the node ended up
	// running: a rejected edit bumps it too, so a completion from an earlier
	// accepted edit was discarded and the baseline went stale.
	const syncQueueRef = useRef<SerialSyncQueue | null>(null)
	if (syncQueueRef.current === null) {
		syncQueueRef.current = createSerialSyncQueue({
			send: syncNodeNetworkSettings,
			onAccepted: (snapshot) => {
				// Only an accepted snapshot becomes the committed node config
				// (and the legacy mirror older builds read).
				useAppSettingStore.getState().commitNetworkSettings(snapshot)
				appliedSnapshotRef.current = snapshot
				setAppliedVersion((version) => version + 1)
				const pending = pendingConfirmRef.current
				if (pending !== null && sameNetworkSettings(pending, snapshot)) {
					pendingConfirmRef.current = null
					setIsConfirming(false)
					didSyncOnLeaveRef.current = true
					blockerRef.current?.proceed()
				}
			},
			onRejected: (snapshot) => {
				const pending = pendingConfirmRef.current
				if (pending !== null && sameNetworkSettings(pending, snapshot)) {
					pendingConfirmRef.current = null
					setIsConfirming(false)
				}
			},
			isCurrent: (snapshot) => {
				const live = liveSettingsRef.current
				return live === null || sameNetworkSettings(snapshot, live)
			},
		})
	}

	const networkSettingsChanged = hasUnappliedNetworkChanges(
		currentSettings,
		appliedSnapshotRef.current
	)

	const shouldSyncNode =
		IS_PAIRING_CAPABLE && isNodeReady && networkSettingsChanged

	// Mirrored for the timer's fire path and the cleanup, both of which run
	// outside this render.
	leavingSettingsRef.current = !inSettings

	const entrySnapshot = useCallback(() => {
		// The node runs the committed snapshot when Settings opens. Warning
		// baselines compare the visit's edits against it, and the accepted
		// baseline seeds from it rather than from a persisted pending draft.
		initialRelayModeRef.current = committedSnapshot.relayMode
		initialRelayFallbackRef.current = committedSnapshot.relayFallback
		initialRelayUrlsRef.current = committedSnapshot.relayUrls
		initialRelayAuthTokenRef.current = committedSnapshot.relayAuthToken
		initialDiscoveryModeRef.current = committedSnapshot.discoveryMode
		initialPkarrRelayUrlRef.current = committedSnapshot.pkarrRelayUrl
		initialDnsOriginRef.current = committedSnapshot.dnsOrigin
		initialNostrRelaysRef.current = committedSnapshot.nostrRelays
		// Later visits keep the baseline: a sync may still be in flight or a
		// correction still owed, and reopening Settings must not call either of
		// them applied.
		appliedSnapshotRef.current = seedAppliedSnapshot(
			appliedSnapshotRef.current,
			committedSnapshot
		)
	}, [committedSnapshot])

	// Snapshot on entry so warnings compare against what the user found when
	// they opened Settings, not against app startup.
	//
	// The warning snapshot is refreshed on every visit. The accepted baseline
	// passed alongside it is not: it only seeds on the first visit and is
	// otherwise advanced by an accepted sync, so a correction still owed to
	// the node survives reopening Settings. Persisted settings load
	// asynchronously, though, so a visit that starts before hydration completes
	// takes its snapshot on the hydration render instead.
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

	// Web has no device node to accept a reconfigure: commit locally once the
	// hydrated draft changes so live sends read the same committed config the
	// native flow commits after node acceptance.
	useEffect(() => {
		if (!hydrated || IS_PAIRING_CAPABLE) return
		if (sameNetworkSettings(currentSettings, committedSnapshot)) return
		useAppSettingStore.getState().commitNetworkSettings(currentSettings)
	}, [hydrated, currentSettings, committedSnapshot])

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

	blockerRef.current = blocker.state === 'blocked' ? blocker : null

	const isLeaveDialogOpen = blocker.state === 'blocked'

	const cancelLeave = () => {
		if (isConfirming) return
		pendingConfirmRef.current = null
		if (blocker.state === 'blocked') blocker.reset()
	}

	// Hands one snapshot to the serial queue, which sends it once the node is
	// free and records it only if the node accepts it. A newer edit replaces a
	// waiting one; nothing accepted is discarded because a newer request is
	// queued behind it.
	const applySettings = useCallback((snapshot: NetworkSettingsSnapshot) => {
		syncQueueRef.current?.request(snapshot)
	}, [])

	const confirmLeave = () => {
		if (blocker.state !== 'blocked' || isConfirming) return
		if (!IS_PAIRING_CAPABLE) {
			// No node to ask; the local commit is what web sends read.
			useAppSettingStore.getState().commitNetworkSettings(currentSettings)
			didSyncOnLeaveRef.current = true
			blocker.proceed()
			return
		}
		const committed = useAppSettingStore.getState().committedNetworkSettings
		if (!isNodeReady || sameNetworkSettings(currentSettings, committed)) {
			// Nothing for the node to accept (already running this config, or no
			// node to reconfigure). A rejected sync never reaches here, so the
			// committed snapshot stays untouched until acceptance.
			didSyncOnLeaveRef.current = true
			blocker.proceed()
			return
		}
		// Confirmed: the dialog's "continue" is the only path that applies a
		// newly chosen discovery mode. Wait for node acceptance before leaving;
		// a rejected config keeps the dialog open with the draft retryable.
		pendingConfirmRef.current = currentSettings
		setIsConfirming(true)
		applySettings(currentSettings)
	}

	// Push the new config to the device node a beat after an edit settles.
	//
	// Running it while Settings is open keeps a relay edit applied even if the
	// user navigates away before the debounce fires (the cleanup flushes it).
	// Leaving with a pending warning is the one exception: the dialog decides,
	// and `confirmLeave` syncs explicitly.
	//
	// `appliedVersion` is in the list although the body never reads it: a sync
	// that lands while the user already changed something else would otherwise
	// leave that change with `shouldSyncNode` still true but this effect not
	// re-running. The fields below also keep a rejected intermediate URL from
	// wedging the sync, since correcting it changes one of them.
	//
	// The early returns run no cleanup, so a leave confirmed in the dialog would
	// leave `didSyncOnLeaveRef` set for a flush that never comes. Clear it there
	// rather than keeping only CodeRabbit's `canSyncNetworkSettings` branch:
	// `shouldSyncNode` is false on the render after a successful `confirmLeave`
	// sync too, and that render would then skip the reset. A previous cleanup
	// has already run by the time this body executes, so no timer is pending.
	// biome-ignore lint/correctness/useExhaustiveDependencies: rerun trigger
	useEffect(() => {
		if (!shouldSyncNode) {
			didSyncOnLeaveRef.current = false
			return
		}
		if (
			!canSyncNetworkSettings({
				inSettings,
				relayWarning: relayWarningType !== null,
				discoveryWarning,
			})
		) {
			didSyncOnLeaveRef.current = false
			return
		}
		// Confirmed custom (custom in the entry snapshot) sends its real URL;
		// an unconfirmed switch to custom is held back for the dialog above.
		const snapshot: NetworkSettingsSnapshot = currentSettings

		const sync = () => {
			applySettings(snapshot)
		}

		let cancelled = false
		const id = window.setTimeout(() => {
			if (!cancelled) sync()
		}, SYNC_DEBOUNCE_MS)
		return () => {
			cancelled = true
			window.clearTimeout(id)
			// Navigating out of Settings before the timer fires: apply the edit
			// now rather than dropping it. `confirmLeave` already synced in that
			// case, so the flag stops a duplicate.
			if (
				shouldFlushOnLeave({
					leavingSettings: leavingSettingsRef.current,
					didSyncOnLeave: didSyncOnLeaveRef.current,
				})
			) {
				sync()
			}
			didSyncOnLeaveRef.current = false
		}
	}, [
		inSettings,
		shouldSyncNode,
		appliedVersion,
		applySettings,
		relayWarningType,
		discoveryWarning,
		currentSettings,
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
					<Button
						variant="secondary"
						size="sm"
						onClick={cancelLeave}
						disabled={isConfirming}
					>
						{t('common:cancel')}
					</Button>
					<Button size="sm" onClick={confirmLeave} disabled={isConfirming}>
						{relayWarningType !== null
							? t('settings.network.relay.confirmContinue')
							: t('settings.network.discovery.confirmContinue')}
					</Button>
				</AlertDialogFooter>
			</AlertDialogContent>
		</AlertDialog>
	)
}
