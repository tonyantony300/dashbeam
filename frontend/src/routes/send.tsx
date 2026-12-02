import { useEffect, useMemo, useRef, useState } from 'react'
import { useLocation, useNavigate } from 'react-router-dom'
import { type SendStage, SendView } from '@/components/screens/SendView'
import { AddContactSheet } from '@/components/sections/AddContactSheet'
import { HistoryList } from '@/components/sections/HistoryList'
import type { DeviceRef } from '@/components/sections/DeviceIcon'
import type { RecipientItem } from '@/components/sections/RecipientList'
import type { Recipient } from '@/components/sections/RecipientProgress'
import { WaitingSends } from '@/components/sections/WaitingSends'
import { useSenderContext } from '@/components/sender/SenderProvider'
import { useDragDrop } from '@/hooks/useDragDrop'
import { usePairing } from '@/hooks/usePairing'
import { useSelectionDetails } from '@/hooks/useSelectionDetails'
import { useTranslation } from '@/i18n'
import {
	FIREWALL_HELP_URL,
	isStuckOnRelay,
	shouldShowFirewallHint,
} from '@/lib/firewall-hint'
import { openExternalUrl } from '@/lib/openExternalUrl'
import {
	contactName,
	isMyDevice,
	isPairedDeviceActive,
	isTrustedDevice,
	type PairedDevice,
} from '@/lib/pairing-api'
import { IS_WEB, IS_WINDOWS } from '@/lib/platform'
import { buildReceiveLink } from '@/lib/receive-link'
import { getPathBaseName, totalSize } from '@/lib/selection-summary'
import type { PeerProgress } from '@/lib/transfer-events'
import { copyTextToClipboard, formatFileSize } from '@/lib/utils'
import { useAppSettingStore } from '@/store/app-setting'
import { useNearbyStore } from '@/store/nearby-store'
import { usePairingDataStore } from '@/store/pairing-data-store'
import { useSenderStore } from '@/store/sender-store'
import { useUnfinishedSendsStore } from '@/store/unfinished-sends-store'
import { useHistoryGroups } from './history-v2'

/** Rows of today's history shown on Send; the rest is on the History page. */
const TODAY_LIMIT = 5

const toDevice = (d: PairedDevice): DeviceRef => ({
	name: contactName(d),
	type: d.device_type,
	online: d.online,
})

const toItem = (d: PairedDevice): RecipientItem => ({
	id: d.endpoint_id,
	name: contactName(d),
	deviceType: d.device_type,
	online: d.online,
	trusted: isTrustedDevice(d),
})

/** A recipient row that will not change any more. */
const isSettled = (peer: PeerProgress | undefined) =>
	peer !== undefined && peer.state !== 'sending'

export function SendPage() {
	const { t } = useTranslation()
	const navigate = useNavigate()
	// The app-wide sender: a second useSender() would subscribe to every event twice.
	const sender = useSenderContext()
	const {
		viewState,
		ticket,
		selectedPaths,
		pathType,
		transferProgress,
		alertDialog,
		pairedInviteStatus,
		handleFileSelect,
		handleFilesSelect,
		startSharing,
		stopSharing,
		closeAlert,
		resetForNewTransfer,
		resumeSend,
	} = sender
	const peerProgress = useSenderStore((s) => s.peerProgress)
	const unfinishedSends = useUnfinishedSendsStore((s) => s.sends)
	const addUnfinished = useUnfinishedSendsStore((s) => s.add)
	const removeUnfinished = useUnfinishedSendsStore((s) => s.remove)
	const confirmUnfinished = useUnfinishedSendsStore((s) => s.confirm)
	const drag = useDragDrop(handleFileSelect, handleFilesSelect)
	const { mimeTypes, sizes } = useSelectionDetails(selectedPaths)
	const [pairOpen, setPairOpen] = useState(false)
	const pairing = usePairing()

	const allDevices = usePairingDataStore((s) => s.devices)
	const devices = useMemo(
		() =>
			allDevices
				.filter(isPairedDeviceActive)
				.sort(
					(a, b) =>
						Number(isMyDevice(b)) - Number(isMyDevice(a)) ||
						Number(b.online) - Number(a.online)
				),
		[allDevices]
	)
	const pairedIds = useMemo(
		() => new Set(allDevices.map((d) => d.endpoint_id)),
		[allDevices]
	)
	const nearbyDevices = useNearbyStore((s) => s.devices)
	const nearby = useMemo(
		() => nearbyDevices.filter((d) => !pairedIds.has(d.endpointId)),
		[nearbyDevices, pairedIds]
	)
	const byId = (id: string) => devices.find((d) => d.endpoint_id === id)
	const nearbyById = (id: string) => nearby.find((d) => d.endpointId === id)
	const isOnlineTarget = (id: string) => !!nearbyById(id) || !!byId(id)?.online
	const nameOf = (id: string) =>
		byId(id)
			? contactName(byId(id) as PairedDevice)
			: (nearbyById(id)?.displayName ?? `${id.slice(0, 8)}…`)
	const deviceOf = (id: string): DeviceRef =>
		byId(id) ? toDevice(byId(id) as PairedDevice) : { name: nameOf(id) }

	// Nearby devices are listed only while the Nearby list is hydrated.
	useEffect(() => {
		void useNearbyStore.getState().hydrate()
	}, [])

	// "Send to <contact>" arrives with that contact's endpoint id in route state.
	const sendTo = (useLocation().state as { sendTo?: string } | null)?.sendTo
	const [picked, setPicked] = useState<string[]>(() => (sendTo ? [sendTo] : []))
	// In the store, not local state: leaving Send mid-transfer must not lose them.
	const recipients = useSenderStore((s) => s.recipients)
	const results = useSenderStore((s) => s.results)
	const setRecipients = useSenderStore((s) => s.setRecipients)
	const setResults = useSenderStore((s) => s.setResults)
	const [linkOpen, setLinkOpen] = useState(false)
	const [offline, setOffline] = useState<{ id: string; name: string } | null>(
		null
	)
	const firewallHintDismissed = useAppSettingStore(
		(s) => s.firewallHintDismissed
	)
	const dismissFirewallHint = useAppSettingStore(
		(s) => s.setFirewallHintDismissed
	)
	const anyStuck =
		IS_WINDOWS &&
		!firewallHintDismissed &&
		Object.values(peerProgress).some((p) => isStuckOnRelay(p, Date.now()))
	// The Nearby list only stays live on the Devices screen; refresh it once a
	// recipient sticks to the relay so we can tell whether it is on this LAN.
	useEffect(() => {
		if (anyStuck) void useNearbyStore.getState().hydrate()
	}, [anyStuck])
	const showFirewallHint = shouldShowFirewallHint({
		isWindows: IS_WINDOWS,
		dismissed: firewallHintDismissed,
		nearbyIds: new Set(nearbyDevices.map((d) => d.endpointId)),
		peers: Object.values(peerProgress),
		now: Date.now(),
	})
	const unfinished = unfinishedSends.find((s) => s.status !== 'queued')

	/** Offline devices go to the waiting list and are sent to once they are online. */
	const queue = (ids: string[]) => {
		for (const id of ids) {
			addUnfinished(
				{
					paths: useSenderStore.getState().selectedPaths,
					endpointId: id,
					deviceName: byId(id)?.display_name ?? null,
					status: 'queued',
				},
				{ isWeb: IS_WEB, now: Date.now() }
			)
		}
	}

	const cancelQueued = (id: string) => {
		for (const s of useUnfinishedSendsStore.getState().sends) {
			if (s.status === 'queued' && s.endpointId === id) removeUnfinished(s.id)
		}
		setOffline(null)
	}

	/** `add`: join a send already in flight instead of replacing it ("Also send to"). */
	const send = async (picks: string[], add = false) => {
		if (!picks.length || !selectedPaths.length) return
		const ids = picks.filter(isOnlineTarget)
		const away = picks.filter((id) => !ids.includes(id))
		queue(away)
		// Named in a notice: the queued device is sent to once it's back.
		const note = away.length ? { id: away[0], name: nameOf(away[0]) } : null
		setPicked([])
		if (!ids.length) {
			await finish()
			setOffline(note)
			return
		}
		setOffline(note)
		useSenderStore.getState().forgetInvites(ids)
		const current = useSenderStore.getState().recipients
		if (add && current) {
			// A recipient that already answered in this share (e.g. failed) is sent to again.
			const results = { ...useSenderStore.getState().results }
			for (const id of ids) delete results[id]
			setResults(results)
			setRecipients([...new Set([...current, ...ids])])
		} else {
			setResults({})
			useSenderStore.getState().clearPeerProgress()
			setRecipients(ids)
		}
		if (!useSenderStore.getState().ticket) {
			await startSharing()
			if (!useSenderStore.getState().ticket) setRecipients(null)
		}
	}

	const tapRecipient = (id: string) =>
		setPicked((p) => (p.includes(id) ? p.filter((x) => x !== id) : [...p, id]))

	// "Send to <contact>" without files: open the picker once on arrival.
	const sendToHandled = useRef(false)
	// biome-ignore lint/correctness/useExhaustiveDependencies: runs once, guarded by the ref
	useEffect(() => {
		if (!sendTo || sendToHandled.current) return
		sendToHandled.current = true
		if (!useSenderStore.getState().selectedPaths.length) void drag.browseFile()
	}, [])

	const finish = async () => {
		await resetForNewTransfer()
		setRecipients(null)
		setResults({})
		setPicked([])
		setOffline(null)
	}

	const cancel = async () => {
		await stopSharing()
		setRecipients(null)
		setResults({})
	}

	const openLink = async () => {
		setLinkOpen(true)
		if (!useSenderStore.getState().ticket) await startSharing()
	}

	const isFailedId = (id: string) =>
		results[id] === false ||
		peerProgress[id]?.state === 'failed' ||
		peerProgress[id]?.state === 'declined'

	// ---------- per-recipient rows while sending ----------
	const shareDone = viewState === 'SUCCESS'
	const resumedDone = (id: string) =>
		shareDone && peerProgress[id]?.state === 'sending'
	const rows: Recipient[] = (recipients ?? []).map((id) => {
		const device = deviceOf(id)
		const ok = results[id]
		const peer = peerProgress[id]
		const status = pairedInviteStatus[id]
		if (ok === false)
			return {
				device,
				value: 0,
				status: t('common:sendScreen.failed'),
				// Unpaired (Nearby) targets that can't be reached are often just hidden.
				hint: byId(id)
					? undefined
					: t('common:sendScreen.hiddenHint', { name: device.name }),
				tone: 'error',
			}
		if (peer?.state === 'declined')
			return {
				device,
				value: 0,
				status: t('common:sendScreen.declined'),
				tone: 'error',
			}
		const value =
			peer && peer.total > 0 ? Math.round((peer.bytes / peer.total) * 100) : 0
		if (peer?.state === 'failed')
			return {
				device,
				value,
				status: t('common:sendScreen.peerFailed'),
				tone: 'error',
			}
		if (peer?.state === 'completed' || resumedDone(id))
			return {
				device,
				value: 100,
				status: t('common:sendScreen.delivered'),
				tone: 'success',
			}
		if (peer?.state === 'sending') {
			const speed = peer.speedBps
				? `${formatFileSize(peer.speedBps)}/s`
				: t('common:sendScreen.sending')
			const stuckOnRelay = isStuckOnRelay(peer, Date.now())
			const route =
				peer.route === 'local'
					? t('common:sendScreen.routeLocal')
					: peer.route === 'direct'
						? t('common:sendScreen.routeDirect')
						: stuckOnRelay
							? t('common:sendScreen.routeRelay')
							: null
			return {
				device,
				value,
				status: route ? `${route} · ${speed}` : speed,
				hint: stuckOnRelay ? t('common:sendScreen.relayHint') : undefined,
			}
		}
		return {
			device,
			value: 0,
			status:
				ok || status === 'sent'
					? t('common:sendScreen.waitingAccept')
					: t('common:sendScreen.asking'),
		}
	})
	const done = (recipients ?? []).every(
		(id) =>
			results[id] === false || isSettled(peerProgress[id]) || resumedDone(id)
	)
	const anyFailed = (recipients ?? []).some(isFailedId)

	const linkMode =
		!recipients && (viewState === 'TRANSPORTING' || viewState === 'SUCCESS')
	const linkDone = viewState === 'SUCCESS'
	const pct = Math.round(transferProgress?.percentage ?? 0)
	const linkRows: Recipient[] = [
		{
			device: { name: t('common:sendScreen.someoneWithLink') },
			value: linkDone ? 100 : pct,
			status: linkDone
				? t('common:sendScreen.delivered')
				: transferProgress?.speedBps
					? `${formatFileSize(transferProgress.speedBps)}/s`
					: t('common:sendScreen.sending'),
			tone: linkDone ? 'success' : 'default',
		},
	]

	const stage: SendStage = recipients
		? !done
			? 'sending'
			: anyFailed
				? 'failed'
				: 'sent'
		: linkMode
			? 'link'
			: selectedPaths.length > 0
				? 'picked'
				: 'idle'

	// ---------- today's transfers ----------
	const history = useHistoryGroups()
	const todayLabel = new Date().toLocaleDateString(undefined, {
		dateStyle: 'medium',
	})
	const todayEntries =
		history.groups.find((g) => g.day === todayLabel)?.entries ?? []

	// ---------- picked files ----------
	const items = selectedPaths.map((p) => {
		const mime = mimeTypes[p] ?? ''
		const size = sizes[p]
		return {
			name: getPathBaseName(p),
			size: typeof size === 'number' ? formatFileSize(size) : '…',
			kind:
				selectedPaths.length === 1 && pathType === 'directory'
					? ('folder' as const)
					: mime.startsWith('image/')
						? ('image' as const)
						: mime.startsWith('video/')
							? ('video' as const)
							: ('file' as const),
		}
	})
	const total = totalSize(selectedPaths, sizes)

	const shareError = alertDialog.isOpen
		? { title: alertDialog.title, description: alertDialog.description }
		: null

	const unfinishedEntry = unfinished
		? { name: getPathBaseName(unfinished.paths[0] ?? '') }
		: null

	const linkUrl = ticket
		? buildReceiveLink(ticket, IS_WEB ? window.location.origin : undefined)
		: null

	return (
		<>
			<SendView
				stage={stage}
				onHistory={() => navigate('/history')}
				selection={
					selectedPaths.length
						? {
								title: t('common:sendScreen.items', {
									count: selectedPaths.length,
								}),
								total: total ? formatFileSize(total) : '…',
								items,
							}
						: null
				}
				onChooseFiles={drag.browseFile}
				onChooseFolder={drag.browseFolder}
				dropProps={drag.dropzoneDragProps}
				myDevices={devices.filter(isMyDevice).map(toItem)}
				contacts={devices.filter((d) => !isMyDevice(d)).map(toItem)}
				nearby={nearby.map((d) => ({
					id: d.endpointId,
					name: d.displayName ?? `${d.endpointId.slice(0, 8)}…`,
					online: true,
					trusted: false,
				}))}
				selected={picked}
				onRecipientTap={tapRecipient}
				onSendSelected={() => void send(picked, !!recipients)}
				onPairDevice={() => setPairOpen(true)}
				onSomeoneElse={openLink}
				offline={offline}
				onCancelOffline={cancelQueued}
				progress={linkMode ? linkRows : rows}
				linkDone={linkDone}
				onRetry={() => void send((recipients ?? []).filter(isFailedId))}
				onDone={() => void finish()}
				onSendMore={() => void finish().then(() => drag.browseFile())}
				onCancelSend={() => void (recipients ? cancel() : finish())}
				notice={shareError}
				onCloseNotice={closeAlert}
				unfinished={unfinishedEntry}
				onResumeUnfinished={() => unfinished && void resumeSend(unfinished)}
				firewallHint={showFirewallHint}
				onDismissFirewallHint={() => dismissFirewallHint(true)}
				onFirewallHelp={() =>
					void openExternalUrl(FIREWALL_HELP_URL).catch(console.error)
				}
				linkOpen={linkOpen}
				onLinkOpenChange={setLinkOpen}
				linkUrl={linkUrl}
				onStopLink={async () => {
					setLinkOpen(false)
					await stopSharing()
				}}
				onCopyLink={() => linkUrl && void copyTextToClipboard(linkUrl)}
				today={
					todayEntries.length > 0 && (
						<HistoryList
							groups={[
								{
									day: t('common:sendScreen.today'),
									entries: todayEntries.slice(0, TODAY_LIMIT),
								},
							]}
						/>
					)
				}
				waiting={
					<WaitingSends
						sends={unfinishedSends}
						devices={allDevices}
						now={Date.now()}
						onConfirm={(id) => confirmUnfinished(id)}
						onRemove={(id) => removeUnfinished(id)}
					/>
				}
			/>
			<AddContactSheet
				open={pairOpen}
				onOpenChange={setPairOpen}
				pairing={pairing}
				mine
			/>
		</>
	)
}
