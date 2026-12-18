import {
	ArrowUpRight,
	BroadcastSignal,
	ChevronRight,
	Link as LinkIcon,
	LocationArrowFill,
	Plus,
	StopFill,
	Xmark,
} from '@gravity-ui/icons'
import {
	type ReactNode,
	useCallback,
	useEffect,
	useMemo,
	useState,
} from 'react'
import { useNavigate } from 'react-router-dom'
import { AppAlertDialog } from '@/components/AppAlertDialog'
import { FileCopyProgressDialog } from '@/components/common/FileCopyProgressDialog'
import { Badge } from '@/components/ds/badge'
import { Button, IconButton } from '@/components/ds/button'
import { Icon } from '@/components/ds/icon'
import { ListRow } from '@/components/ds/list-row'
import { Card, PageTitle } from '@/components/ds/page'
import { Progress } from '@/components/ds/progress'
import { SectionHeader } from '@/components/ds/section-header'
import { Tile } from '@/components/ds/tile'
import { ComposeTextDialog } from '@/components/sender/ComposeTextDialog'
import { ShareLinkPanel } from '@/components/sender/ShareLinkPanel'
import {
	AlertDialog,
	AlertDialogClose,
	AlertDialogContent,
	AlertDialogDescription,
	AlertDialogFooter,
	AlertDialogHeader,
	AlertDialogTitle,
} from '@/components/ui/alert-dialog'
import { useDragDrop } from '@/hooks/useDragDrop'
import {
	formatClock,
	formatEta,
	useRecentTransfers,
} from '@/hooks/useRecentTransfers'
import { useSelectionDetails } from '@/hooks/useSelectionDetails'
import { useSender } from '@/hooks/useSender'
import { useTranslation } from '@/i18n'
import { deviceGlyph } from '@/lib/device-glyph'
import { IS_PAIRING_CAPABLE, IS_TAURI } from '@/lib/platform'
import { listen, type UnlistenFn } from '@/lib/platform-api'
import { getPathBaseName, totalSize } from '@/lib/selection-summary'
import { replaceTextItem, stageTextItem } from '@/lib/text-item-actions'
import {
	resolvePeerLabel,
	summarizeTransferItems,
	type TransferRecord,
} from '@/lib/transfer-history'
import { cn, formatFileSize } from '@/lib/utils'
import { useSenderStore } from '@/store/sender-store'
import { AddTray } from './add-tray'
import { DeviceList, DeviceSearch, targetKey } from './device-picker'
import { ItemLead } from './file-icon'
import { useLastSent } from './use-last-sent'
import {
	type SendTarget,
	sameTarget,
	type TargetRow,
	type TargetSort,
	useSendTargets,
} from './use-send-targets'

type ItemKind = 'file' | 'folder' | 'message'
type T = (key: string, options?: Record<string, unknown>) => string

type RecipientState =
	| 'inviting'
	| 'invited'
	| 'accepted'
	| 'done'
	| 'declined'
	| 'failed'
type Recipient = { target: SendTarget; state: RecipientState }
/** A send that never reached its device, kept in the feed for this session. */
type Missed = {
	id: string
	title: string
	lead: { kind: ItemKind; name?: string }
	name: string
	state: 'declined' | 'failed'
	at: number
}

const TERMINAL: RecipientState[] = ['done', 'declined', 'failed']

/**
 * Send (approved frame -W1NrdF_Ac, PR 377 + C): add tray, a scrolling list of
 * the staged items, the Transfers feed, and a Devices panel where you tick one
 * or more devices and press "Send to …". One share runs at a time (the engine
 * serves one ticket); several devices get invites to that same share, which
 * stays up in broadcast mode until each one has finished or dropped out.
 */
export function SendPage({
	visible,
	onTransferStateChange,
}: {
	visible: boolean
	onTransferStateChange?: (isSharing: boolean) => void
}) {
	const { t } = useTranslation()
	const navigate = useNavigate()
	const sender = useSender()
	const {
		viewState,
		isSharing,
		isTransporting,
		ticket,
		selectedPaths,
		selectedPath,
		isLoading,
		copySuccess,
		alertDialog,
		transferProgress,
		isBroadcastMode,
		activeConnectionCount,
		pairedDevices,
		onInvitePairedDevice,
		onInviteNearbyDevice,
		handleFileSelect,
		handleFilesSelect,
		clearSelectedPath,
		removeSelectedPaths,
		startSharing,
		stopSharing,
		copyTicket,
		closeAlert,
		resetForNewTransfer,
	} = sender
	const textItems = useSenderStore((s) => s.textItems)
	const setIsBroadcastMode = useSenderStore((s) => s.setIsBroadcastMode)

	const drag = useDragDrop(handleFileSelect, handleFilesSelect)
	const { mimeTypes, sizes } = useSelectionDetails(selectedPaths)
	const lastSent = useLastSent()
	const [sort, setSort] = useState<TargetSort>('recent')
	const targets = useSendTargets(pairedDevices, visible, lastSent, sort)
	const { records, refresh } = useRecentTransfers('send', 20)

	const [query, setQuery] = useState('')
	const [picked, setPicked] = useState<SendTarget[]>([])
	/** Devices the live share went to (empty = a link share). */
	const [recipients, setRecipients] = useState<Recipient[]>([])
	const [pendingInvites, setPendingInvites] = useState<SendTarget[]>([])
	const [showLink, setShowLink] = useState(false)
	const [missed, setMissed] = useState<Missed[]>([])
	const [composer, setComposer] = useState<{
		open: boolean
		editPath: string | null
	}>({ open: false, editPath: null })

	const live = viewState !== 'IDLE'
	const linkLive = live && (recipients.length === 0 || showLink)

	const setRecipientState = useCallback(
		(target: SendTarget, state: RecipientState) =>
			setRecipients((prev) =>
				prev.map((r) => (sameTarget(r.target, target) ? { ...r, state } : r))
			),
		[]
	)

	useEffect(() => {
		onTransferStateChange?.(isSharing)
	}, [isSharing, onTransferStateChange])

	// The invites need the ticket, which lands a render after startSharing.
	useEffect(() => {
		if (!pendingInvites.length || !ticket || viewState === 'IDLE') return
		const batch = pendingInvites
		setPendingInvites([])
		void (async () => {
			for (const target of batch) {
				const invite =
					target.kind === 'paired' ? onInvitePairedDevice : onInviteNearbyDevice
				const delivered = await invite(target.endpointId)
				setRecipientState(target, delivered ? 'invited' : 'failed')
			}
		})()
	}, [
		pendingInvites,
		ticket,
		viewState,
		onInvitePairedDevice,
		onInviteNearbyDevice,
		setRecipientState,
	])

	// Accept / decline from each device.
	useEffect(() => {
		if (!recipients.length) return
		let unlisten: UnlistenFn | undefined
		let cancelled = false
		void listen<unknown>('paired-invite-response', (event) => {
			try {
				const payload = (
					typeof event.payload === 'string'
						? JSON.parse(event.payload)
						: event.payload
				) as { endpoint_id?: string; response?: string }
				const id = payload?.endpoint_id?.toLowerCase()
				if (!id) return
				setRecipients((prev) =>
					prev.map((r) =>
						r.target.endpointId.toLowerCase() === id &&
						!TERMINAL.includes(r.state)
							? {
									...r,
									state:
										payload.response === 'accepted' ? 'accepted' : 'declined',
								}
							: r
					)
				)
			} catch {
				// Ignore malformed payloads.
			}
		}).then((fn) => {
			if (cancelled) fn()
			else unlisten = fn
		})
		return () => {
			cancelled = true
			unlisten?.()
		}
	}, [recipients.length])

	// Each finished transfer of a multi-device share marks the device that
	// accepted first as done (the engine doesn't say which peer finished).
	useEffect(() => {
		if (!recipients.length || !isBroadcastMode) return
		let unlisten: UnlistenFn | undefined
		let cancelled = false
		void listen('transfer-completed', () => {
			setRecipients((prev) => {
				const index =
					prev.findIndex((r) => r.state === 'accepted') >= 0
						? prev.findIndex((r) => r.state === 'accepted')
						: prev.findIndex((r) => r.state === 'invited')
				if (index < 0) return prev
				return prev.map((r, i) => (i === index ? { ...r, state: 'done' } : r))
			})
		}).then((fn) => {
			if (cancelled) fn()
			else unlisten = fn
		})
		return () => {
			cancelled = true
			unlisten?.()
		}
	}, [recipients.length, isBroadcastMode])

	const items = useMemo(
		() =>
			selectedPaths.map((path) => {
				const text = textItems[path]
				const kind: ItemKind =
					text !== undefined
						? 'message'
						: mimeTypes[path] === 'inode/directory'
							? 'folder'
							: 'file'
				return { path, kind, text, name: getPathBaseName(path) }
			}),
		[selectedPaths, textItems, mimeTypes]
	)
	const bytes = totalSize(selectedPaths, sizes)
	const sendTitle = feedTitle(
		items.map((i) =>
			i.kind === 'message' ? t('common:sendPage.message') : i.name
		),
		t
	)
	const nameOf = useCallback(
		(target: SendTarget) =>
			targets.find((r) => sameTarget(r.target, target))?.name ??
			t('common:sender.pairedDevices.unknownPeer'),
		[targets, t]
	)

	// The share is over once every device finished or dropped out: stop it and
	// keep the ones that never got it in the feed.
	useEffect(() => {
		if (!live || !recipients.length || pendingInvites.length) return
		if (!recipients.every((r) => TERMINAL.includes(r.state))) return
		const timer = setTimeout(() => {
			const lead = items[0]
			setMissed((prev) => [
				...recipients
					.filter((r) => r.state === 'declined' || r.state === 'failed')
					.map((r) => ({
						id: `${Date.now()}-${targetKey(r.target)}`,
						title: sendTitle,
						lead: { kind: lead?.kind ?? 'file', name: lead?.name },
						name: nameOf(r.target),
						state: r.state as 'declined' | 'failed',
						at: Date.now(),
					})),
				...prev,
			])
			setRecipients([])
			setShowLink(false)
			void resetForNewTransfer().then(() => refresh())
		}, 2500)
		return () => clearTimeout(timer)
	}, [
		live,
		recipients,
		pendingInvites.length,
		items,
		sendTitle,
		nameOf,
		resetForNewTransfer,
		refresh,
	])

	// A single-device (or link) send that finished becomes a row in the feed.
	useEffect(() => {
		if (viewState !== 'SUCCESS' || isBroadcastMode) return
		void refresh()
		setRecipients([])
		setShowLink(false)
		void resetForNewTransfer()
	}, [viewState, isBroadcastMode, refresh, resetForNewTransfer])

	// A share that ends (stopped, failed) takes its recipients with it.
	useEffect(() => {
		if (viewState === 'IDLE' && !isLoading && !pendingInvites.length) {
			setRecipients((prev) => (prev.length ? [] : prev))
			setShowLink(false)
		}
	}, [viewState, isLoading, pendingInvites.length])

	// A device that went offline can't stay ticked.
	useEffect(() => {
		setPicked((prev) => {
			const next = prev.filter(
				(p) => targets.find((r) => sameTarget(r.target, p))?.available
			)
			return next.length === prev.length ? prev : next
		})
	}, [targets])

	const toggle = (target: SendTarget) =>
		setPicked((prev) =>
			prev.some((p) => sameTarget(p, target))
				? prev.filter((p) => !sameTarget(p, target))
				: [...prev, target]
		)

	const send = async (to: SendTarget[]) => {
		if (!selectedPaths.length) return
		if (live) {
			// Also send: more devices on the share that is already up.
			setIsBroadcastMode(true)
			setRecipients((prev) => [
				...prev,
				...to.map((target) => ({ target, state: 'inviting' as const })),
			])
			setPendingInvites((prev) => [...prev, ...to])
			setPicked([])
			return
		}
		setIsBroadcastMode(to.length > 1)
		setRecipients(to.map((target) => ({ target, state: 'inviting' })))
		setPendingInvites(to)
		setShowLink(to.length === 0)
		setPicked([])
		await startSharing()
		if (useSenderStore.getState().viewState === 'IDLE') {
			setRecipients([])
			setPendingInvites([])
			setIsBroadcastMode(false)
		}
	}

	const sendWithLink = () => {
		if (live) setShowLink(true)
		else void send([])
	}

	const submitText = async (text: string) => {
		if (composer.editPath) {
			await replaceTextItem(composer.editPath, text)
			return
		}
		const path = await stageTextItem(text)
		await handleFilesSelect([path], 'file')
	}

	const canSend = picked.length > 0 && items.length > 0 && !isLoading
	const sendLabel = !picked.length
		? t('common:send')
		: picked.length === 1
			? t(
					live ? 'common:sendPage.alsoSendTo' : 'common:sendPage.sendToDevice',
					{ name: nameOf(picked[0]) }
				)
			: t(
					live
						? 'common:sendPage.alsoSendToCount'
						: 'common:sendPage.sendToCount',
					{ count: picked.length }
				)
	const sendingCount = live && recipients.length ? 1 : 0
	const inShare = live ? recipients.map((r) => r.target) : []

	const title = (
		<PageTitle
			title={t('common:send')}
			badge={
				<>
					{sendingCount ? (
						<Badge tone="info" lead="spinner">
							{t('common:sendPage.sendingCount', { count: sendingCount })}
						</Badge>
					) : null}
					{linkLive ? (
						<Badge
							tone="success"
							icon={<Icon icon={BroadcastSignal} size="xs" />}
						>
							{t('common:sendPage.linkLive')}
						</Badge>
					) : null}
				</>
			}
		/>
	)

	const itemsCard =
		items.length > 0 ? (
			<section className="flex flex-col overflow-hidden rounded-xl border border-line bg-raised shadow-card">
				<div className="flex min-h-[52px] items-center gap-2 border-line border-b py-2.5 pr-2 pl-4">
					<span className="text-label font-semibold text-foreground">
						{items.length === 1
							? t('common:sendPage.itemCountOne')
							: t('common:sendPage.itemCount', { count: items.length })}
					</span>
					<span className="flex-1 text-caption text-foreground-tertiary tabular-nums">
						{bytes ? formatFileSize(bytes) : null}
					</span>
					{live ? null : (
						<Button tone="ghost" size="sm" onClick={clearSelectedPath}>
							{t('common:sendPage.clear')}
						</Button>
					)}
				</div>
				<div
					className={cn(
						'flex max-h-[270px] flex-col p-1',
						items.length > 4 && 'scroll-fade pb-4'
					)}
				>
					{items.map((item) => {
						const size = sizes[item.path]
						const desc =
							item.kind === 'message'
								? t('common:sendPage.messageChars', {
										count: item.text?.length ?? 0,
									})
								: item.kind === 'folder'
									? [
											t('common:sendPage.folder'),
											size ? formatFileSize(size) : null,
										]
											.filter(Boolean)
											.join(' · ')
									: size
										? formatFileSize(size)
										: null
						return (
							<ListRow
								key={item.path}
								interactive={item.kind === 'message' && !live}
								onClick={
									item.kind === 'message' && !live
										? () => setComposer({ open: true, editPath: item.path })
										: undefined
								}
								lead={
									<ItemLead
										kind={item.kind}
										name={item.name}
										mimeType={mimeTypes[item.path]}
									/>
								}
								title={
									item.kind === 'message'
										? t('common:sendPage.message')
										: item.name
								}
								desc={desc}
								trail={
									live ? null : (
										<IconButton
											label={t('common:sender.removeItem')}
											onClick={(event) => {
												event.stopPropagation()
												removeSelectedPaths([item.path])
											}}
										>
											<Icon icon={Xmark} size="sm" />
										</IconButton>
									)
								}
							/>
						)
					})}
				</div>
			</section>
		) : null

	const linkCard = linkLive ? (
		<Card className="gap-4">
			<ShareLinkPanel
				selectedPaths={selectedPaths}
				selectedPath={selectedPath}
				ticket={ticket}
				copySuccess={copySuccess}
				isTransporting={isTransporting}
				isCompleted={false}
				isBroadcastMode={isBroadcastMode}
				activeConnectionCount={activeConnectionCount}
				transferProgress={transferProgress}
				onCopyTicket={copyTicket}
				onSetBroadcast={setIsBroadcastMode}
				onStopSharing={stopSharing}
			/>
		</Card>
	) : null

	const progress =
		transferProgress && (isTransporting || isBroadcastMode)
			? transferProgress
			: null
	const progressDetail = progress
		? [
				`${Math.round(progress.percentage)}%`,
				formatEta(progress)
					? t('common:sendPage.left', { time: formatEta(progress) })
					: null,
			]
				.filter(Boolean)
				.join(' · ')
		: null

	const stopButton = (
		<IconButton
			label={t('common:sender.stopSharing')}
			onClick={() => void stopSharing()}
		>
			<Icon icon={StopFill} size="sm" />
		</IconButton>
	)

	let liveRow: ReactNode = null
	if (live && recipients.length === 1) {
		const only = recipients[0]
		const failed = only.state === 'failed' || only.state === 'declined'
		liveRow = (
			<ListRow
				trailMode="status"
				lead={
					<ItemLead
						kind={items[0]?.kind ?? 'file'}
						name={items[0]?.name}
						mimeType={mimeTypes[items[0]?.path ?? '']}
					/>
				}
				title={sendTitle}
				desc={
					progress && !failed ? (
						[
							t('common:sendPage.toDevice', { name: nameOf(only.target) }),
							progressDetail,
						]
							.filter(Boolean)
							.join(' · ')
					) : (
						<span className={cn(!failed && 'shimmer-text')}>
							{t('common:sendPage.toDevice', { name: nameOf(only.target) })}
							{' · '}
							{recipientText(only.state, t)}
						</span>
					)
				}
				below={
					progress && !failed ? <Progress value={progress.percentage} /> : null
				}
				trail={
					<>
						{failed ? (
							<Badge tone="danger" lead="failed">
								{only.state === 'declined'
									? t('common:sendPage.declined')
									: t('common:sendPage.notDelivered')}
							</Badge>
						) : (
							<Badge tone="info" lead="spinner">
								{progress
									? t('common:sendPage.sending')
									: t('common:sendPage.waiting')}
							</Badge>
						)}
						{stopButton}
					</>
				}
			/>
		)
	} else if (live && recipients.length > 1) {
		const done = recipients.filter((r) => r.state === 'done').length
		liveRow = (
			<div className="flex flex-col">
				<ListRow
					trailMode="status"
					lead={
						<Tile tone="info">
							<Icon icon={ArrowUpRight} />
						</Tile>
					}
					title={sendTitle}
					desc={[
						t('common:sendPage.toDevices', { count: recipients.length }),
						items.length === 1
							? t('common:sendPage.itemCountOne')
							: t('common:sendPage.itemCount', { count: items.length }),
						bytes ? formatFileSize(bytes) : null,
					]
						.filter(Boolean)
						.join(' · ')}
					trail={
						<>
							<Badge tone="info" lead="spinner">
								{t('common:sendPage.ofSent', {
									done,
									count: recipients.length,
								})}
							</Badge>
							{stopButton}
						</>
					}
				/>
				<div className="mt-[-2px] mr-3 mb-2 ml-[60px] flex flex-col gap-0.5 border-line border-l-2 py-0.5 pl-3">
					{recipients.map((r) => (
						<RecipientLine
							key={targetKey(r.target)}
							row={targets.find((x) => sameTarget(x.target, r.target))}
							name={nameOf(r.target)}
							state={r.state}
							detail={
								r.state === 'accepted' && progressDetail
									? `${t('common:sendPage.receiving')} · ${progressDetail}`
									: recipientText(r.state, t)
							}
							progress={
								r.state === 'accepted' && progress ? progress.percentage : null
							}
						/>
					))}
				</div>
			</div>
		)
	}

	const feedCount = records.length + missed.length + (liveRow ? 1 : 0)
	const feed =
		feedCount > 0 ? (
			<section className="flex min-h-0 flex-col gap-1 lg:flex-1">
				<SectionHeader
					title={t('common:sendPage.transfers')}
					meta={t('common:sendPage.todayCount', { count: feedCount })}
					actions={
						IS_TAURI ? (
							<Button
								tone="ghost"
								size="sm"
								onClick={() => navigate('/history')}
							>
								{t('common:sendPage.allHistory')}
							</Button>
						) : null
					}
				/>
				<div className="-mx-3 flex min-h-0 flex-col gap-0.5 lg:scroll-fade lg:flex-1 lg:pb-6">
					{liveRow}
					{missed.map((row) => (
						<ListRow
							key={row.id}
							trailMode="status"
							lead={<ItemLead kind={row.lead.kind} name={row.lead.name} />}
							title={row.title}
							desc={`${t('common:sendPage.toDevice', { name: row.name })} · ${formatClock(row.at)}`}
							trail={
								<Badge tone="danger" lead="failed">
									{row.state === 'declined'
										? t('common:sendPage.declined')
										: t('common:sendPage.notDelivered')}
								</Badge>
							}
						/>
					))}
					{records.map((record) => (
						<HistoryRow
							key={record.id}
							record={record}
							pairedDevices={pairedDevices}
						/>
					))}
				</div>
			</section>
		) : null

	const empty =
		items.length === 0 && !live && feedCount === 0 ? (
			<div className="flex flex-1 flex-col items-center justify-center gap-1 py-10 text-center">
				<span className="text-label text-foreground">
					{t('common:sendPage.emptyTitle')}
				</span>
				<span className="text-desc text-foreground-secondary">
					{t('common:sendPage.emptyDesc')}
				</span>
			</div>
		) : null

	// Settings shows a back link to Send for this visit, so one tap returns
	// here instead of going up to the Settings list first.
	const pair = () =>
		navigate('/settings/devices', {
			state: { backTo: '/', backLabelKey: 'common:send' },
		})
	const sendButton = (
		<Button
			tone="primary"
			width="full"
			disabled={!canSend}
			onClick={() => void send(picked)}
			icon={<Icon icon={LocationArrowFill} size="sm" />}
		>
			{sendLabel}
		</Button>
	)
	const linkDisabled = items.length === 0 || isLoading || linkLive

	const deviceList = (search: string) =>
		IS_PAIRING_CAPABLE ? (
			<DeviceList
				rows={targets}
				picked={picked}
				inShare={inShare}
				onToggle={toggle}
				sort={sort}
				onSortChange={setSort}
				query={search}
			/>
		) : null

	return (
		<div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-y-auto lg:overflow-hidden">
			<div className="flex flex-1 flex-col px-4 pt-[calc(1rem+var(--safe-area-top))] sm:px-8 sm:pt-6 lg:min-h-0 lg:pt-0">
				<div className="shrink-0 lg:flex lg:h-[72px] lg:items-center">
					{title}
				</div>
				<div className="grid flex-1 grid-cols-1 gap-8 pt-5 lg:min-h-0 lg:grid-cols-[minmax(0,1fr)_320px] lg:pt-2">
					<section className="flex flex-col gap-5 lg:min-h-0">
						<div className="flex shrink-0 flex-col gap-2.5">
							<AddTray
								isDragActive={drag.isDragActive}
								disabled={live || isLoading}
								onFiles={drag.addMoreFiles}
								onFolder={drag.addMoreFolders}
								onText={() => setComposer({ open: true, editPath: null })}
								dragProps={drag.dropzoneDragProps}
							/>
							{itemsCard}
							{linkCard}
						</div>

						{/* Phone and narrow windows: devices sit in the page flow. */}
						<div className="flex flex-col lg:hidden">
							{targets.length > 6 ? (
								<DeviceSearch value={query} onChange={setQuery} />
							) : null}
							{deviceList(targets.length > 6 ? query : '')}
							<div className="-mx-3 mt-2 flex flex-col">
								{IS_PAIRING_CAPABLE ? (
									<ActionRow
										icon={Plus}
										label={t('common:sendPage.pairDevice')}
										onClick={pair}
									/>
								) : null}
								<ActionRow
									icon={LinkIcon}
									label={t('common:sendPage.sendWithLink')}
									disabled={linkDisabled}
									onClick={sendWithLink}
								/>
							</div>
						</div>

						{feed}
						{empty}
					</section>

					<aside className="hidden min-h-0 flex-col gap-2.5 lg:flex">
						{IS_PAIRING_CAPABLE ? (
							<>
								<DeviceSearch value={query} onChange={setQuery} onPair={pair} />
								<div className="scroll-fade -mx-3 min-h-0 flex-1 px-3 pb-6">
									{deviceList(query)}
								</div>
							</>
						) : (
							<div className="flex-1" />
						)}
						<div className="flex shrink-0 flex-col gap-2 pb-6">
							{IS_PAIRING_CAPABLE ? sendButton : null}
							<Button
								tone="secondary"
								width="full"
								disabled={linkDisabled}
								onClick={sendWithLink}
								icon={<Icon icon={LinkIcon} size="sm" />}
							>
								{t('common:sendPage.sendWithLink')}
							</Button>
						</div>
					</aside>
				</div>
			</div>

			{/* Phone: the Send button stays above the tab bar. */}
			{IS_PAIRING_CAPABLE ? (
				<div className="sticky bottom-0 z-10 mt-4 border-line border-t bg-ground px-4 py-3 sm:px-8 lg:hidden">
					{sendButton}
				</div>
			) : (
				<div className="h-6 lg:hidden" />
			)}

			<ComposeTextDialog
				open={composer.open}
				onOpenChange={(open) => setComposer((prev) => ({ ...prev, open }))}
				initialText={
					composer.editPath ? textItems[composer.editPath] : undefined
				}
				onSubmit={submitText}
			/>
			<AppAlertDialog
				isOpen={drag.alertDialog.isOpen}
				title={drag.alertDialog.title}
				description={drag.alertDialog.description}
				type={drag.alertDialog.type}
				onClose={drag.closeAlert}
			/>
			<FileCopyProgressDialog
				open={drag.isCopying}
				fileName={drag.copyFileName}
				progress={drag.copyProgress}
				totalBytes={drag.copyTotalBytes}
				onCancel={drag.cancelCopy}
			/>
			<AlertDialog open={alertDialog.isOpen} onOpenChange={closeAlert}>
				<AlertDialogContent>
					<AlertDialogHeader>
						<AlertDialogTitle>{alertDialog.title}</AlertDialogTitle>
						<AlertDialogDescription>
							{alertDialog.description}
						</AlertDialogDescription>
					</AlertDialogHeader>
					<AlertDialogFooter>
						<AlertDialogClose
							onClick={closeAlert}
							render={<Button tone="secondary">{t('common:cancel')}</Button>}
						/>
						<AlertDialogClose
							onClick={() => {
								void stopSharing()
								closeAlert()
							}}
							render={
								<Button tone="danger">{t('common:sender.stopSharing')}</Button>
							}
						/>
					</AlertDialogFooter>
				</AlertDialogContent>
			</AlertDialog>
		</div>
	)
}

function recipientText(state: RecipientState, t: T) {
	switch (state) {
		case 'inviting':
			return t('common:sendPage.asking')
		case 'invited':
			return t('common:sendPage.waitingAccept')
		case 'accepted':
			return t('common:sendPage.receiving')
		case 'done':
			return t('common:sendPage.sent')
		case 'declined':
			return t('common:sendPage.declined')
		default:
			return t('common:sendPage.notReachable')
	}
}

/** One device under a multi-device send (canvas RecipientRow). */
function RecipientLine({
	row,
	name,
	state,
	detail,
	progress,
}: {
	row?: TargetRow
	name: string
	state: RecipientState
	detail: string
	progress: number | null
}) {
	const { t } = useTranslation()
	const failed = state === 'failed' || state === 'declined'
	return (
		<div className="flex min-h-10 items-center gap-2.5 py-1">
			<Icon
				icon={deviceGlyph(row?.deviceType ?? null)}
				size="sm"
				className="text-foreground-secondary"
			/>
			<div className="flex min-w-0 flex-1 flex-col gap-1">
				<div className="flex min-w-0 items-baseline gap-2">
					<span className="truncate text-desc font-medium text-foreground">
						{name}
					</span>
					<span
						className={cn(
							'truncate text-caption text-foreground-tertiary tabular-nums',
							(state === 'inviting' || state === 'invited') && 'shimmer-text'
						)}
					>
						{detail}
					</span>
				</div>
				{progress !== null ? <Progress value={progress} /> : null}
			</div>
			{state === 'done' ? (
				<Badge tone="success" lead="done">
					{t('common:sendPage.sent')}
				</Badge>
			) : failed ? (
				<Badge tone="danger" lead="failed">
					{state === 'declined'
						? t('common:sendPage.declined')
						: t('common:sendPage.failed')}
				</Badge>
			) : null}
		</div>
	)
}

/** Full-width row with a chevron (phone: Pair a device, Send with a link). */
function ActionRow({
	icon,
	label,
	onClick,
	disabled,
}: {
	icon: typeof Plus
	label: string
	onClick: () => void
	disabled?: boolean
}) {
	return (
		<ListRow
			role="button"
			tabIndex={disabled ? -1 : 0}
			aria-disabled={disabled}
			interactive={!disabled}
			state={disabled ? 'dim' : 'default'}
			onClick={disabled ? undefined : onClick}
			onKeyDown={(event) => {
				if (disabled || (event.key !== 'Enter' && event.key !== ' ')) return
				event.preventDefault()
				onClick()
			}}
			lead={
				<Tile>
					<Icon icon={icon} />
				</Tile>
			}
			title={label}
			trail={
				<Icon
					icon={ChevronRight}
					size="sm"
					className="text-foreground-tertiary"
				/>
			}
		/>
	)
}

/** "first item + N more" (DESIGN.md §6, transfers grouping). */
function feedTitle(names: string[], t: T) {
	if (names.length <= 1) return names[0] ?? ''
	return t('common:sendPage.andMore', {
		first: names[0],
		count: names.length - 1,
	})
}

function HistoryRow({
	record,
	pairedDevices,
}: {
	record: TransferRecord
	pairedDevices: { endpoint_id: string; display_name: string }[]
}) {
	const { t } = useTranslation()
	const summary = summarizeTransferItems(record)
	const title =
		summary.kind === 'message'
			? t('common:sendPage.message')
			: summary.kind === 'named'
				? summary.name
				: summary.kind === 'counted'
					? t('common:sendPage.itemCount', { count: summary.count })
					: t('common:sendPage.itemCount', { count: record.itemCount })
	const peer = resolvePeerLabel(record, pairedDevices)
	const done = record.status === 'completed'
	const failed = record.status === 'failed' || record.status === 'interrupted'
	const desc = [
		peer
			? t('common:sendPage.toDevice', { name: peer })
			: t('common:sendPage.viaLink'),
		failed && record.error ? record.error : null,
		!failed && record.payloadBytes ? formatFileSize(record.payloadBytes) : null,
		formatClock(record.endedAt ?? record.startedAt),
	]
		.filter(Boolean)
		.join(' · ')
	return (
		<ListRow
			trailMode="status"
			lead={
				<ItemLead
					kind={
						summary.kind === 'message'
							? 'message'
							: record.pathType === 'directory'
								? 'folder'
								: 'file'
					}
					name={record.rootName}
				/>
			}
			title={title}
			desc={desc}
			trail={
				done ? (
					<Badge tone="success" lead="done">
						{summary.kind === 'message'
							? t('common:sendPage.delivered')
							: t('common:sendPage.sent')}
					</Badge>
				) : failed ? (
					<Badge tone="danger" lead="failed">
						{summary.kind === 'message'
							? t('common:sendPage.notDelivered')
							: t('common:sendPage.failed')}
					</Badge>
				) : (
					<Badge>{t('common:sendPage.stopped')}</Badge>
				)
			}
		/>
	)
}
