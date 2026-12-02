import { LinkIcon, QrCodeIcon, WifiHighIcon } from '@phosphor-icons/react'
import { useEffect, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import {
	Drawer,
	DrawerFooter,
	DrawerHeader,
	DrawerPanel,
	DrawerPopup,
	DrawerTitle,
} from '@/components/ui/drawer'
import { Input } from '@/components/ui/input'
import { toastManager } from '@/components/ui/toast'
import type { usePairing } from '@/hooks/usePairing'
import { useTranslation } from '@/i18n'
import {
	acceptInviteLink,
	contactName,
	createInviteLink,
	formatDeviceTypeLabel,
	requestNearbyPair,
	setPairedRelationship,
} from '@/lib/pairing-api'
import { pairedDeviceStep } from '@/lib/added-device'
import { IS_MOBILE, IS_NEARBY_CAPABLE } from '@/lib/platform'
import { copyTextToClipboard } from '@/lib/utils'
import { startNearbyListeners, useNearbyStore } from '@/store/nearby-store'
import { useNearbyVerificationStore } from '@/store/nearby-verification-store'
import { DeviceIcon } from './DeviceIcon'
import { ListGroup, ListRow } from './ListRow'
import { NearbyFallback } from './NearbyFallback'
import { SettingsList } from './SettingsList'
import { ShareLink } from './ShareLink'
import { StatusNotice } from './StatusNotice'
import { Waiting } from './Waiting'

type Pairing = ReturnType<typeof usePairing>
type Tab = 'qr' | 'nearby' | 'link'

/** "Pair a device": my code, enter theirs, Nearby, or a link. `mine` also marks the new device as one of mine. */
export function AddContactSheet({
	open,
	onOpenChange,
	pairing,
	mine = false,
}: {
	open: boolean
	onOpenChange: (open: boolean) => void
	pairing: Pairing
	mine?: boolean
}) {
	const { t } = useTranslation()
	const [tab, setTab] = useState<Tab>('qr')
	const [joinCode, setJoinCode] = useState('')
	const [added, setAdded] = useState<string | null>(null)
	const known = useRef<string[] | null>(null)
	const {
		devices,
		hasHydrated,
		openHostPairing,
		trustDevice,
		hostExpiresIn,
		refreshDevices,
	} = pairing

	// Joining needs the host window open; open it while the sheet is up.
	// biome-ignore lint/correctness/useExhaustiveDependencies: opening only; the snapshot is taken below
	useEffect(() => {
		if (!open) {
			known.current = null
			setAdded(null)
			return
		}
		if (hostExpiresIn == null)
			void openHostPairing().catch(() =>
				toastManager.add({
					title: t('common:settings.devices.pairFailed'),
					type: 'error',
				})
			)
	}, [open])

	// Snapshot once the list is hydrated; a device that appears after that is the one just added.
	useEffect(() => {
		if (!open) return
		const step = pairedDeviceStep(
			known.current,
			hasHydrated,
			devices.map((d) => d.endpoint_id)
		)
		known.current = step.known
		if (!step.added) return
		setAdded(step.added)
		if (mine) {
			void setPairedRelationship(step.added, 'mine')
				.then(() => refreshDevices())
				.catch(() => {})
			void trustDevice(step.added, true).catch(() => {})
		}
	}, [open, hasHydrated, devices, mine, refreshDevices, trustDevice])

	const code = pairing.pairingCode ?? pairing.pairingTicket
	const addedDevice = devices.find((d) => d.endpoint_id === added)

	const copy = (text: string | null = code) => {
		if (!text) return
		void copyTextToClipboard(text).then(() =>
			toastManager.add({
				title: t('common:contacts.add.copied'),
				type: 'success',
			})
		)
	}

	const join = async () => {
		try {
			await pairing.join(joinCode)
			setJoinCode('')
		} catch {
			toastManager.add({
				title: t('common:settings.devices.pairFailed'),
				type: 'error',
			})
		}
	}

	const qr = (
		<>
			{code ? (
				<ShareLink
					url={code}
					note={t('common:pairing.codeNote')}
					onCopy={() => copy(code)}
				/>
			) : (
				<StatusNotice tone="warning" title={t('common:contacts.add.noCode')} />
			)}
			<form
				className="flex gap-2"
				onSubmit={(e) => {
					e.preventDefault()
					void join()
				}}
			>
				<Input
					className="rounded-full"
					value={joinCode}
					onChange={(e: React.ChangeEvent<HTMLInputElement>) =>
						setJoinCode(e.target.value)
					}
					placeholder={t('common:contacts.add.pastePlaceholder')}
					aria-label={t('common:contacts.add.pastePlaceholder')}
				/>
				<Button
					type="submit"
					className="rounded-full"
					disabled={!joinCode.trim() || pairing.isJoining}
				>
					{t('common:contacts.add.join')}
				</Button>
			</form>
		</>
	)

	return (
		<Drawer open={open} onOpenChange={onOpenChange}>
			<DrawerPopup showBar>
				<DrawerHeader>
					<DrawerTitle>
						{addedDevice
							? t(
									mine
										? 'common:contacts.add.deviceAdded'
										: 'common:contacts.add.added',
									{ name: contactName(addedDevice) }
								)
							: t('common:pairing.title')}
					</DrawerTitle>
				</DrawerHeader>
				<DrawerPanel className="flex flex-col gap-4">
					{addedDevice ? (
						<>
							<div className="flex flex-col items-center gap-2 text-center">
								<DeviceIcon type={addedDevice.device_type} size="lg" />
								<div className="font-semibold text-sm">
									{contactName(addedDevice)}
								</div>
								<div className="text-muted-foreground text-xs">
									{formatDeviceTypeLabel(addedDevice.device_type)}
								</div>
							</div>
							<SettingsList
								rows={[
									{
										kind: 'toggle',
										label: t('common:contacts.acceptWithoutAsking'),
										on: addedDevice.trusted,
										onChange: (on) =>
											void trustDevice(addedDevice.endpoint_id, on).catch(
												() => {}
											),
									},
								]}
							/>
						</>
					) : (
						<>
							<AddTabs tab={tab} onChange={setTab} />
							{tab === 'qr' && qr}
							{tab === 'nearby' && (
								<NearbyTab
									onSent={() => onOpenChange(false)}
									onFallback={setTab}
								/>
							)}
							{tab === 'link' && (
								<LinkTab copy={copy} onSent={() => onOpenChange(false)} />
							)}
						</>
					)}
				</DrawerPanel>
				{addedDevice && (
					<DrawerFooter className="*:rounded-full">
						<Button size="lg" onClick={() => onOpenChange(false)}>
							{t('common:contacts.add.done')}
						</Button>
					</DrawerFooter>
				)}
			</DrawerPopup>
		</Drawer>
	)
}

function AddTabs({ tab, onChange }: { tab: Tab; onChange: (t: Tab) => void }) {
	const { t } = useTranslation()
	const tabs = [
		['qr', t('common:contacts.add.tabQr'), QrCodeIcon],
		['nearby', t('common:contacts.add.tabNearby'), WifiHighIcon],
		['link', t('common:contacts.add.tabLink'), LinkIcon],
	] as const
	return (
		<div className="flex gap-1 rounded-full bg-muted p-1">
			{tabs.map(([k, label, Icon]) => (
				<button
					key={k}
					type="button"
					aria-pressed={k === tab}
					onClick={() => onChange(k)}
					className="flex flex-1 items-center justify-center gap-1.5 rounded-full py-1.5 text-muted-foreground text-sm aria-pressed:bg-background aria-pressed:font-medium aria-pressed:text-foreground aria-pressed:shadow-sm"
				>
					<Icon className="size-4" />
					{label}
				</button>
			))}
		</div>
	)
}

/** One-time 10-minute invite links; both sides confirm before pairing. */
function LinkTab({
	copy,
	onSent,
}: {
	copy: (text: string) => void
	onSent: () => void
}) {
	const { t } = useTranslation()
	const [link, setLink] = useState<string | null>(null)
	const [paste, setPaste] = useState('')
	const [busy, setBusy] = useState(false)

	const create = async () => {
		setBusy(true)
		try {
			setLink(await createInviteLink())
		} catch {
			toastManager.add({ title: t('common:contacts.failed'), type: 'error' })
		} finally {
			setBusy(false)
		}
	}

	const accept = async () => {
		setBusy(true)
		try {
			if (!(await acceptInviteLink(paste.trim())))
				throw new Error(t('common:contacts.add.linkUnreachable'))
			toastManager.add({
				title: t('common:contacts.add.linkSent'),
				type: 'success',
			})
			setPaste('')
			onSent()
		} catch (error) {
			toastManager.add({
				title: t('common:contacts.add.linkFailed'),
				description: error instanceof Error ? error.message : String(error),
				type: 'error',
			})
		} finally {
			setBusy(false)
		}
	}

	return (
		<>
			{link ? (
				<div
					onClick={(e) =>
						(e.target as HTMLElement).closest('button') ? copy(link) : undefined
					}
				>
					<ShareLink url={link} note={t('common:contacts.add.linkNote')} />
				</div>
			) : (
				<Button
					className="rounded-full"
					disabled={busy}
					onClick={() => void create()}
				>
					{t('common:contacts.add.createLink')}
				</Button>
			)}
			<form
				className="flex gap-2"
				onSubmit={(e) => {
					e.preventDefault()
					void accept()
				}}
			>
				<Input
					className="rounded-full"
					value={paste}
					onChange={(e: React.ChangeEvent<HTMLInputElement>) =>
						setPaste(e.target.value)
					}
					placeholder={t('common:contacts.add.pasteLink')}
					aria-label={t('common:contacts.add.pasteLink')}
				/>
				<Button
					type="submit"
					className="rounded-full"
					disabled={!paste.trim() || busy}
				>
					{t('common:contacts.add.join')}
				</Button>
			</form>
		</>
	)
}

const FIRST_SCAN_MS = 5000

function NearbyTab({
	onSent,
	onFallback,
}: {
	onSent: () => void
	onFallback: (tab: Tab) => void
}) {
	const { t } = useTranslation()
	const devices = useNearbyStore((s) => s.devices)
	const unavailableReason = useNearbyStore((s) => s.unavailableReason)
	const hydrate = useNearbyStore((s) => s.hydrate)
	const showVerification = useNearbyVerificationStore((s) => s.show)
	const [pending, setPending] = useState<string | null>(null)
	const [scanned, setScanned] = useState(false)

	useEffect(() => {
		if (!IS_NEARBY_CAPABLE) return
		let disposed = false
		let stop: (() => void) | undefined
		void hydrate()
		void startNearbyListeners().then((s) => {
			if (disposed) s()
			else stop = s
		})
		return () => {
			disposed = true
			stop?.()
		}
	}, [hydrate])

	// Hold the empty state through the first scan so it doesn't flash.
	useEffect(() => {
		const id = setTimeout(() => setScanned(true), FIRST_SCAN_MS)
		return () => clearTimeout(id)
	}, [])

	if (!IS_NEARBY_CAPABLE || unavailableReason || devices.length === 0) {
		const blocked = !IS_NEARBY_CAPABLE
			? t('common:contacts.add.nearbyNotSupported')
			: unavailableReason
				? t('common:contacts.add.nearbyBlocked')
				: undefined
		if (!blocked && !scanned)
			return <Waiting title={t('common:contacts.add.nearbyScanning')} />
		// Phones show a QR to the person beside them; desktops share a link.
		const qr = {
			label: t('common:contacts.add.showQr'),
			onClick: () => onFallback('qr'),
		}
		const link = {
			label: t('common:contacts.add.shareLink'),
			onClick: () => onFallback('link'),
		}
		return (
			<NearbyFallback
				blocked={blocked}
				details={unavailableReason}
				primary={IS_MOBILE ? qr : link}
				secondary={
					IS_MOBILE
						? link
						: { label: t('common:contacts.add.typeCode'), onClick: qr.onClick }
				}
			/>
		)
	}

	const add = async (endpointId: string, name: string) => {
		setPending(endpointId)
		try {
			if (!(await requestNearbyPair(endpointId))) throw new Error('undelivered')
			// Only show a code once the request actually reached them.
			showVerification({ endpointId, name })
			onSent()
		} catch {
			toastManager.add({
				title: t('common:settings.devices.nearby.inviteFailed'),
				type: 'error',
			})
		} finally {
			setPending(null)
		}
	}

	return (
		<>
			<ListGroup>
				{devices.map((d) => {
					const name =
						d.identified && d.displayName
							? d.displayName
							: `${d.endpointId.slice(0, 8)}…`
					return (
						<ListRow
							key={d.endpointId}
							icon={<DeviceIcon type={d.deviceType} />}
							title={name}
							subtitle={t('common:contacts.add.onThisNetwork')}
							trailing={
								<Button
									size="sm"
									className="rounded-full"
									disabled={pending != null}
									onClick={() => void add(d.endpointId, name)}
								>
									{t('common:contacts.add.add')}
								</Button>
							}
						/>
					)
				})}
			</ListGroup>
			<p className="text-muted-foreground text-xs">
				{t('common:contacts.add.nearbyNote')}
			</p>
		</>
	)
}
