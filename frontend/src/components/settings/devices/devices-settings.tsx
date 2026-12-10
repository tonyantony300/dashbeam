import {
	Ellipsis,
	Pencil as PencilGlyph,
	Plus as PlusGlyph,
	ShieldCheck,
	TrashBin,
} from '@gravity-ui/icons'
import { Badge as DsBadge } from '@/components/ds/badge'
import { Button as DsButton, IconButton } from '@/components/ds/button'
import { Icon as DsIcon, Spinner } from '@/components/ds/icon'
import { ListRow } from '@/components/ds/list-row'
import { Tile } from '@/components/ds/tile'
import { Menu, MenuItem, MenuPopup, MenuTrigger } from '@/components/ui/menu'
import { deviceGlyph } from '@/lib/device-glyph'
import { useEffect, useId, useMemo, useRef, useState } from 'react'
import { Copy, Loader2, Pencil } from 'lucide-react'
import { useTranslation } from '../../../i18n'
import { usePairing } from '../../../hooks/usePairing'
import { Button } from '../../ui/button'
import {
	AlertDialog,
	AlertDialogContent,
	AlertDialogDescription,
	AlertDialogFooter,
	AlertDialogHeader,
	AlertDialogTitle,
} from '../../ui/alert-dialog'
import { Input } from '../../ui/input'
import { Label } from '../../ui/label'
import { toastManager } from '../../ui/toast'
import { Frame, FrameDescription, FramePanel, FrameTitle } from '../../ui/frame'
import { IS_PAIRING_CAPABLE } from '@/lib/platform'
import {
	deviceSubtitle,
	isPairedDeviceActive,
	isTrustedDevice,
	matchesPairedDeviceSearch,
	sortPairedDevicesForSettings,
} from '@/lib/pairing-api'
import { getPairedSendCounts } from '@/lib/paired-send-counts'
import { deviceTypeIcon } from '@/lib/device-icon'
import { copyTextToClipboard } from '@/lib/utils'
import { DevicePairingStatus } from '../../pairing/DevicePairingStatus'
import { NearbyDevices } from '../../pairing/NearbyDevices'
import { PairedDevicesSearchField } from '../../pairing/PairedDevicesSearchField'

function PairJoinModal({
	open,
	isLoading,
	onClose,
	onJoin,
}: {
	open: boolean
	isLoading: boolean
	onClose: () => void
	onJoin: (ticket: string) => Promise<void>
}) {
	const formId = useId()
	const { t } = useTranslation()
	const [code, setCode] = useState('')
	// Bumped on dismiss so a join that settles later can't close (or clear) a
	// dialog the user has since reopened.
	const dismissals = useRef(0)

	const dismiss = () => {
		dismissals.current += 1
		setCode('')
		onClose()
	}

	const handleJoin = async () => {
		if (isLoading || !code.trim()) return
		const startedAt = dismissals.current
		try {
			await onJoin(code)
			if (dismissals.current === startedAt) {
				setCode('')
				onClose()
			}
			toastManager.add({
				title: t('common:settings.devices.devicePaired'),
				type: 'success',
			})
		} catch (error) {
			console.error(error)
			toastManager.add({
				title: t('common:settings.devices.pairFailed'),
				type: 'error',
			})
		}
	}

	return (
		<AlertDialog
			open={open}
			onOpenChange={(next) => {
				if (!next) dismiss()
			}}
		>
			<AlertDialogContent>
				<form
					hidden
					id={formId}
					onSubmit={(event) => {
						event.preventDefault()
						void handleJoin()
					}}
					onReset={dismiss}
				/>
				<AlertDialogHeader>
					<AlertDialogTitle>
						{t('common:settings.devices.enterCode')}
					</AlertDialogTitle>
					<AlertDialogDescription>
						{t('common:settings.devices.joinHint')}
					</AlertDialogDescription>
				</AlertDialogHeader>
				<div className="px-6 pb-6">
					<Input
						value={code}
						form={formId}
						onChange={(event: React.ChangeEvent<HTMLInputElement>) =>
							setCode(event.target.value)
						}
						placeholder={t('common:settings.devices.codePlaceholder')}
						className="font-mono text-xs"
						autoComplete="off"
					/>
				</div>
				<AlertDialogFooter>
					<Button type="reset" form={formId} variant="outline">
						{t('common:cancel')}
					</Button>
					<Button
						type="submit"
						form={formId}
						disabled={isLoading || !code.trim()}
					>
						{isLoading ? (
							<>
								<Loader2 className="w-4 h-4 mr-2 animate-spin" />
								{t('common:settings.devices.pairing')}
							</>
						) : (
							t('common:settings.devices.pairDevice')
						)}
					</Button>
				</AlertDialogFooter>
			</AlertDialogContent>
		</AlertDialog>
	)
}

function RenameDeviceModal({
	open,
	title,
	description,
	initialName,
	onClose,
	onSave,
}: {
	open: boolean
	title: string
	description: string
	initialName: string
	onClose: () => void
	onSave: (name: string) => Promise<void>
}) {
	const formId = useId()
	const { t } = useTranslation()
	const [name, setName] = useState(initialName)
	const [saving, setSaving] = useState(false)

	useEffect(() => {
		if (open) setName(initialName)
	}, [open, initialName])

	const handleSave = async () => {
		const trimmed = name.trim()
		if (saving || !trimmed) return
		setSaving(true)
		try {
			await onSave(trimmed)
			onClose()
			toastManager.add({
				title: t('common:settings.devices.nameSaved'),
				type: 'success',
			})
		} catch (error) {
			console.error(error)
			toastManager.add({
				title: t('common:settings.devices.nameSaveFailed'),
				type: 'error',
			})
		} finally {
			setSaving(false)
		}
	}

	return (
		<AlertDialog
			open={open}
			onOpenChange={(next) => {
				if (!next) onClose()
			}}
		>
			<AlertDialogContent>
				<form
					hidden
					id={formId}
					onSubmit={(event) => {
						event.preventDefault()
						void handleSave()
					}}
					onReset={onClose}
				/>
				<AlertDialogHeader>
					<AlertDialogTitle>{title}</AlertDialogTitle>
					<AlertDialogDescription>{description}</AlertDialogDescription>
				</AlertDialogHeader>
				<div className="px-6 pb-6">
					<Label htmlFor="device-display-name">
						{t('common:settings.devices.deviceName')}
					</Label>
					<Input
						id="device-display-name"
						form={formId}
						value={name}
						maxLength={64}
						onChange={(event: React.ChangeEvent<HTMLInputElement>) =>
							setName(event.target.value)
						}
						placeholder={t('common:settings.devices.deviceNamePlaceholder')}
						className="mt-2"
						autoFocus
					/>
				</div>
				<AlertDialogFooter>
					<Button type="reset" form={formId} variant="outline">
						{t('common:cancel')}
					</Button>
					<Button type="submit" form={formId} disabled={saving || !name.trim()}>
						{t('common:settings.devices.saveName')}
					</Button>
				</AlertDialogFooter>
			</AlertDialogContent>
		</AlertDialog>
	)
}

/** A one-click action that is hard to undo gets a confirmation step. */
function ConfirmModal({
	open,
	title,
	description,
	confirmLabel,
	errorTitle,
	onClose,
	onConfirm,
}: {
	open: boolean
	title: string
	description: string
	confirmLabel: string
	errorTitle: string
	onClose: () => void
	onConfirm: () => Promise<void>
}) {
	const { t } = useTranslation()
	const [saving, setSaving] = useState(false)

	const handleConfirm = async () => {
		setSaving(true)
		try {
			await onConfirm()
			onClose()
		} catch (error) {
			console.error(error)
			toastManager.add({ title: errorTitle, type: 'error' })
		} finally {
			setSaving(false)
		}
	}

	return (
		<AlertDialog
			open={open}
			onOpenChange={(next) => {
				if (!next) onClose()
			}}
		>
			<AlertDialogContent>
				<AlertDialogHeader>
					<AlertDialogTitle>{title}</AlertDialogTitle>
					<AlertDialogDescription>{description}</AlertDialogDescription>
				</AlertDialogHeader>
				<AlertDialogFooter>
					<Button
						type="button"
						variant="outline"
						disabled={saving}
						onClick={onClose}
					>
						{t('common:cancel')}
					</Button>
					<Button
						type="button"
						variant="destructive"
						disabled={saving}
						onClick={handleConfirm}
					>
						{saving ? <Loader2 className="w-4 h-4 mr-2 animate-spin" /> : null}
						{confirmLabel}
					</Button>
				</AlertDialogFooter>
			</AlertDialogContent>
		</AlertDialog>
	)
}

export function DevicesSettings({
	section = 'all',
}: {
	/** Settings splits this view: This device, and Paired devices. */
	section?: 'all' | 'this' | 'paired'
} = {}) {
	const { t } = useTranslation()
	const {
		devices,
		thisDevice,
		pairingCode,
		pairingTicket,
		hostExpiresIn,
		isJoining,
		isLoading,
		hostPairedCount,
		isNodeReady,
		isPairingDataPending,
		nodeStatus,
		openHostPairing,
		closeHostPairing,
		join,
		forget,
		renameThisDevice,
		renameDevice,
		trustDevice,
	} = usePairing()
	const [joinOpen, setJoinOpen] = useState(false)
	const [renameThisOpen, setRenameThisOpen] = useState(false)
	const [renamePeerId, setRenamePeerId] = useState<string | null>(null)
	const [trustPeerId, setTrustPeerId] = useState<string | null>(null)
	const [forgetPeerId, setForgetPeerId] = useState<string | null>(null)
	const [searchQuery, setSearchQuery] = useState('')
	// Removal waits on delivering `Forget`, which takes seconds when the peer is
	// listed online but gone. Keyed by endpoint id so one removal doesn't freeze
	// the other rows' buttons.
	const [forgettingIds, setForgettingIds] = useState<ReadonlySet<string>>(
		new Set()
	)
	const [copied, setCopied] = useState(false)

	const sortedDevices = useMemo(
		() => sortPairedDevicesForSettings(devices, getPairedSendCounts()),
		[devices]
	)

	const filteredDevices = useMemo(
		() =>
			sortedDevices.filter((device) =>
				matchesPairedDeviceSearch(device, searchQuery)
			),
		[sortedDevices, searchQuery]
	)

	// When a peer joins our open pairing window, confirm success instead of
	// leaving the host countdown looking active after the backend closed it.
	useEffect(() => {
		if (hostPairedCount === 0) return
		toastManager.add({
			title: t('common:settings.devices.devicePaired'),
			type: 'success',
		})
	}, [hostPairedCount, t])

	if (!IS_PAIRING_CAPABLE) {
		return (
			<Frame>
				<FramePanel>
					<div className="space-y-2">
						<FrameTitle>{t('common:settings.devices.title')}</FrameTitle>
						<FrameDescription>
							{t('common:settings.devices.desktopOnly')}
						</FrameDescription>
					</div>
				</FramePanel>
			</Frame>
		)
	}

	const handleForget = async (endpointId: string) => {
		setForgettingIds((prev) => new Set(prev).add(endpointId))
		try {
			await forget(endpointId)
			toastManager.add({
				title: t('common:settings.devices.deviceRemoved'),
				type: 'success',
			})
		} finally {
			// The row unmounts on success, but this state lives on the list.
			setForgettingIds((prev) => {
				const next = new Set(prev)
				next.delete(endpointId)
				return next
			})
		}
	}

	const copyPairingCode = async () => {
		try {
			const code = pairingCode ?? pairingTicket
			if (code) {
				await copyTextToClipboard(code)
				setCopied(true)
				window.setTimeout(() => setCopied(false), 2000)
				// Open the pairing window in the background — never block copy.
				void openHostPairing().catch((error) => {
					console.error(error)
					toastManager.add({
						title: t('common:settings.devices.pairFailed'),
						type: 'error',
					})
				})
				return
			}

			// Code not hydrated yet: generate + open host, then copy.
			const ticket = await openHostPairing()
			if (!ticket) return
			await copyTextToClipboard(ticket)
			setCopied(true)
			window.setTimeout(() => setCopied(false), 2000)
		} catch (error) {
			console.error(error)
			toastManager.add({
				title: t('common:settings.devices.pairFailed'),
				type: 'error',
			})
		}
	}

	const cancelHost = async () => {
		await closeHostPairing()
	}

	const renamePeer = devices.find((d) => d.endpoint_id === renamePeerId)
	const trustPeer = devices.find((d) => d.endpoint_id === trustPeerId)
	const forgetPeer = devices.find((d) => d.endpoint_id === forgetPeerId)
	const ThisDeviceIcon = deviceTypeIcon(thisDevice?.device_type)
	const readyToPaint = !isPairingDataPending
	const displayPairingCode = pairingCode ?? pairingTicket
	const hostWindowOpen =
		hostExpiresIn != null && hostExpiresIn > 0 && !!pairingTicket

	return (
		<div className="flex flex-col gap-4">
			{!readyToPaint ? (
				<div role="status" aria-busy="true" aria-label={t('common:loading')}>
					<Frame>
						<FramePanel className="flex flex-col gap-6 min-h-48">
							<div className="space-y-2">
								<FrameTitle>{t('common:settings.devices.title')}</FrameTitle>
								<FrameDescription>
									{t('common:settings.devices.description')}
								</FrameDescription>
							</div>
							<div className="flex items-center gap-2 text-sm text-muted-foreground">
								<Loader2 className="h-4 w-4 animate-spin" />
								{t('common:loading')}
							</div>
						</FramePanel>
					</Frame>
				</div>
			) : !isNodeReady ? (
				<Frame>
					<FramePanel>
						<div className="space-y-2">
							<FrameTitle>{t('common:settings.devices.title')}</FrameTitle>
							<FrameDescription>
								{t('common:settings.devices.nodeUnavailableTitle')}
							</FrameDescription>
							<p className="text-sm text-muted-foreground">
								{nodeStatus.reason
									? nodeStatus.reason
									: t('common:settings.devices.nodeUnavailableHint')}
							</p>
						</div>
					</FramePanel>
				</Frame>
			) : (
				<>
					{thisDevice && section !== 'paired' ? (
						<Frame>
							<FramePanel className="flex flex-col gap-4">
								<div className="space-y-1">
									<FrameTitle>
										{t('common:settings.devices.thisDevice')}
									</FrameTitle>
									<FrameDescription>
										{t('common:settings.devices.thisDeviceHint')}
									</FrameDescription>
								</div>
								{/* Mobile: stacked. Desktop: name left, pairing code title+code right. */}
								<div className="flex min-w-0 flex-col gap-3 overflow-hidden sm:flex-row sm:items-start sm:justify-between sm:gap-4">
									<div className="flex min-w-0 items-start gap-3">
										<div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-md bg-muted text-muted-foreground">
											<ThisDeviceIcon className="h-5 w-5" />
										</div>
										<div className="min-w-0 flex-1">
											<div className="flex min-w-0 items-center gap-1">
												<p className="min-w-0 truncate font-medium">
													{thisDevice.display_name}
												</p>
												<Button
													type="button"
													variant="ghost"
													size="icon-xs"
													className="shrink-0 text-muted-foreground"
													aria-label={t('common:settings.devices.rename')}
													onClick={() => setRenameThisOpen(true)}
												>
													<Pencil className="size-3" />
												</Button>
											</div>
											<p className="min-w-0 truncate text-xs text-muted-foreground">
												{deviceSubtitle(thisDevice)}
											</p>
										</div>
									</div>
									<div className="flex min-w-0 flex-col gap-1 sm:items-end">
										<p className="shrink-0 font-medium">
											{t('common:settings.devices.pairingCode')}
										</p>
										<div className="flex min-w-0 items-center gap-1.5">
											{displayPairingCode ? (
												<span
													className="min-w-0 flex-1 truncate font-mono text-xs text-muted-foreground sm:max-w-64 sm:flex-none sm:text-right"
													title={displayPairingCode}
												>
													{displayPairingCode}
												</span>
											) : null}
											<Button
												type="button"
												variant="ghost"
												size="icon-sm"
												className="shrink-0 text-muted-foreground sm:size-6"
												disabled={isLoading}
												aria-label={
													copied
														? t('common:settings.devices.copied')
														: t('common:sender.copyToClipboard')
												}
												onClick={copyPairingCode}
											>
												{isLoading && !displayPairingCode ? (
													<Loader2 className="size-4 animate-spin sm:size-3" />
												) : (
													<Copy className="size-4 sm:size-3" />
												)}
											</Button>
										</div>
									</div>
								</div>

								{hostWindowOpen ? (
									<div className="flex flex-wrap items-center justify-between gap-2 text-sm">
										<p className="text-muted-foreground">
											{t('common:settings.devices.hostStillOpen', {
												seconds: hostExpiresIn,
											})}
										</p>
										<Button
											type="button"
											size="sm"
											variant="ghost"
											onClick={cancelHost}
										>
											{t('common:settings.devices.cancelPairing')}
										</Button>
									</div>
								) : null}
							</FramePanel>
						</Frame>
					) : null}

					{section !== 'this' ? (
						<Frame>
							<FramePanel className="flex flex-col gap-6">
								<div className="flex flex-col gap-4 sm:flex-row sm:items-start sm:justify-between">
									<div className="space-y-2 min-w-0">
										<FrameTitle>
											{t('common:settings.devices.title')}
										</FrameTitle>
										<FrameDescription>
											{t('common:settings.devices.description')}
										</FrameDescription>
									</div>
									<DsButton
										className="shrink-0"
										onClick={() => setJoinOpen(true)}
										icon={<DsIcon icon={PlusGlyph} size="sm" />}
									>
										{t('common:settingsPage.pairDevice')}
									</DsButton>
								</div>

								{sortedDevices.length === 0 ? (
									<div className="py-8 text-center text-sm text-muted-foreground border-t">
										<p className="font-medium text-foreground mb-2">
											{t('common:settings.devices.noPairedDevices')}
										</p>
										<p>{t('common:settings.devices.noPairedDevicesHint')}</p>
									</div>
								) : (
									<div className="space-y-3 border-t pt-4">
										<PairedDevicesSearchField
											value={searchQuery}
											onChange={setSearchQuery}
											namespace="settings"
										/>

										{filteredDevices.length === 0 ? (
											<p className="py-8 text-center text-sm text-muted-foreground">
												{t('common:settings.devices.searchNoResults')}
											</p>
										) : (
											<div className="-mx-1 flex flex-col divide-y divide-line">
												{filteredDevices.map((device) => {
													const isActive = isPairedDeviceActive(device)
													const isForgetting = forgettingIds.has(
														device.endpoint_id
													)
													const trusted = isTrustedDevice(device)
													return (
														<ListRow
															key={device.endpoint_id}
															className="rounded-none px-1"
															state={
																device.online || !isActive ? 'default' : 'dim'
															}
															lead={
																<Tile
																	presence={
																		device.online ? 'online' : 'offline'
																	}
																>
																	<DsIcon
																		icon={deviceGlyph(device.device_type)}
																	/>
																</Tile>
															}
															title={device.display_name}
															desc={
																isActive
																	? deviceSubtitle(device)
																	: t('common:settings.devices.unpairedHint')
															}
															trail={
																<>
																	{!isActive ? (
																		<DevicePairingStatus
																			device={device}
																			namespace="settings"
																		/>
																	) : !device.online ? (
																		<DsBadge>
																			{t('common:shell.offline')}
																		</DsBadge>
																	) : trusted ? (
																		<DsBadge
																			tone="success"
																			icon={
																				<DsIcon icon={ShieldCheck} size="xs" />
																			}
																		>
																			{t('common:settingsPage.trusted')}
																		</DsBadge>
																	) : (
																		<DsBadge>
																			{t('common:settingsPage.askFirst')}
																		</DsBadge>
																	)}
																	<Menu>
																		<MenuTrigger
																			render={
																				<IconButton
																					label={t(
																						'common:settingsPage.deviceActions',
																						{
																							name: device.display_name,
																						}
																					)}
																					disabled={isForgetting}
																				/>
																			}
																		>
																			{isForgetting ? (
																				<Spinner size="sm" />
																			) : (
																				<DsIcon icon={Ellipsis} size="sm" />
																			)}
																		</MenuTrigger>
																		<MenuPopup align="end">
																			{isActive ? (
																				<MenuItem
																					onClick={() =>
																						setRenamePeerId(device.endpoint_id)
																					}
																				>
																					<DsIcon
																						icon={PencilGlyph}
																						size="sm"
																					/>
																					{t('common:settings.devices.rename')}
																				</MenuItem>
																			) : null}
																			{isActive ? (
																				<MenuItem
																					onClick={() => {
																						// Turning trust on is confirmed in a
																						// dialog; turning it off is not.
																						if (!trusted) {
																							setTrustPeerId(device.endpoint_id)
																							return
																						}
																						void trustDevice(
																							device.endpoint_id,
																							false
																						).catch((error) => {
																							console.error(error)
																							toastManager.add({
																								title: t(
																									'common:settings.devices.trustFailed'
																								),
																								type: 'error',
																							})
																						})
																					}}
																				>
																					<DsIcon
																						icon={ShieldCheck}
																						size="sm"
																					/>
																					{trusted
																						? t(
																								'common:settingsPage.stopTrusting'
																							)
																						: t(
																								'common:settingsPage.trustDevice'
																							)}
																				</MenuItem>
																			) : null}
																			<MenuItem
																				variant="destructive"
																				onClick={() =>
																					setForgetPeerId(device.endpoint_id)
																				}
																			>
																				<DsIcon icon={TrashBin} size="sm" />
																				{t(
																					'common:settings.devices.removeDevice'
																				)}
																			</MenuItem>
																		</MenuPopup>
																	</Menu>
																</>
															}
														/>
													)
												})}
											</div>
										)}
									</div>
								)}
							</FramePanel>
						</Frame>
					) : null}

					{section !== 'this' ? <NearbyDevices /> : null}

					<PairJoinModal
						open={joinOpen}
						isLoading={isJoining}
						onClose={() => setJoinOpen(false)}
						onJoin={join}
					/>
					{thisDevice ? (
						<RenameDeviceModal
							open={renameThisOpen}
							title={t('common:settings.devices.renameThisDevice')}
							description={t('common:settings.devices.renameThisDeviceHint')}
							initialName={thisDevice.display_name}
							onClose={() => setRenameThisOpen(false)}
							onSave={async (name) => {
								await renameThisDevice(name)
							}}
						/>
					) : null}
					{renamePeer ? (
						<RenameDeviceModal
							open
							title={t('common:settings.devices.renameDevice')}
							description={t('common:settings.devices.renameDeviceHint')}
							initialName={renamePeer.display_name}
							onClose={() => setRenamePeerId(null)}
							onSave={async (name) => {
								await renameDevice(renamePeer.endpoint_id, name)
							}}
						/>
					) : null}
					{trustPeer ? (
						<ConfirmModal
							open
							title={t('common:settings.devices.trustConfirmTitle', {
								name: trustPeer.display_name,
							})}
							description={t('common:settings.devices.trustConfirmBody')}
							confirmLabel={t('common:settings.devices.trustConfirmAction')}
							errorTitle={t('common:settings.devices.trustFailed')}
							onClose={() => setTrustPeerId(null)}
							onConfirm={async () => {
								await trustDevice(trustPeer.endpoint_id, true)
							}}
						/>
					) : null}
					{forgetPeer ? (
						<ConfirmModal
							open
							title={t('common:settings.devices.removeConfirmTitle', {
								name: forgetPeer.display_name,
							})}
							description={t('common:settings.devices.removeConfirmBody')}
							confirmLabel={t('common:settings.devices.removeConfirmAction')}
							errorTitle={t('common:settings.devices.removeFailed')}
							onClose={() => setForgetPeerId(null)}
							onConfirm={async () => {
								await handleForget(forgetPeer.endpoint_id)
							}}
						/>
					) : null}
				</>
			)}
		</div>
	)
}
