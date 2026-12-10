import {
	File as FileGlyph,
	Folder,
	LocationArrowFill,
	Pencil,
	QrCode,
	StopFill,
} from '@gravity-ui/icons'
import { useEffect, useMemo, useState } from 'react'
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
import { getPathBaseName, totalSize } from '@/lib/selection-summary'
import { textSnippet } from '@/lib/text-item'
import { replaceTextItem, stageTextItem } from '@/lib/text-item-actions'
import {
	resolvePeerLabel,
	summarizeTransferItems,
	type TransferRecord,
} from '@/lib/transfer-history'
import { formatFileSize } from '@/lib/utils'
import { useSenderStore } from '@/store/sender-store'
import { AddTray } from './add-tray'
import { ItemLead } from './file-icon'
import { SendToPanel } from './send-to-panel'
import { StagedChip } from './staged-chip'
import { TargetChip } from './target-chip'
import { type SendTarget, sameTarget, useSendTargets } from './use-send-targets'

type ItemKind = 'file' | 'folder' | 'message'

/**
 * Send, option C "live transfers" (DESIGN.md §6): add tray, To send card,
 * Transfers feed and a Send-to panel. One share runs at a time (the engine
 * serves one ticket), so the composer locks while it is live.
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
		pairedInviteStatus,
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
	const targets = useSendTargets(pairedDevices, visible)
	const { records, refresh } = useRecentTransfers('send')

	const [target, setTarget] = useState<SendTarget | null>(null)
	/** The device the live share went to (null = link). */
	const [sentTo, setSentTo] = useState<SendTarget | null>(null)
	const [pendingInvite, setPendingInvite] = useState<SendTarget | null>(null)
	const [composer, setComposer] = useState<{
		open: boolean
		editPath: string | null
	}>({
		open: false,
		editPath: null,
	})

	useEffect(() => {
		onTransferStateChange?.(isSharing)
	}, [isSharing, onTransferStateChange])

	useEffect(() => {
		if (viewState === 'IDLE' && isBroadcastMode) setIsBroadcastMode(false)
	}, [viewState, isBroadcastMode, setIsBroadcastMode])

	// The invite needs the ticket, which lands a render after startSharing.
	useEffect(() => {
		if (!pendingInvite || !ticket || viewState !== 'SHARING') return
		const invite =
			pendingInvite.kind === 'paired'
				? onInvitePairedDevice
				: onInviteNearbyDevice
		setPendingInvite(null)
		void invite(pendingInvite.endpointId)
	}, [
		pendingInvite,
		ticket,
		viewState,
		onInvitePairedDevice,
		onInviteNearbyDevice,
	])

	// A finished send becomes a row in the feed: reset the composer for the next.
	useEffect(() => {
		if (viewState !== 'SUCCESS' || isBroadcastMode) return
		void refresh()
		setSentTo(null)
		void resetForNewTransfer()
	}, [viewState, isBroadcastMode, refresh, resetForNewTransfer])

	// A device that went offline can't stay picked.
	useEffect(() => {
		if (!target) return
		const row = targets.find((r) => sameTarget(r.target, target))
		if (!row?.available) setTarget(null)
	}, [targets, target])

	const live = viewState !== 'IDLE'
	const linkLive = live && !sentTo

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
	const stats = [
		items.length === 1
			? t('common:sendPage.itemCountOne')
			: t('common:sendPage.itemCount', { count: items.length }),
		bytes ? formatFileSize(bytes) : null,
	]
		.filter(Boolean)
		.join(' · ')

	const send = async (to: SendTarget | null) => {
		if (!selectedPaths.length) return
		setSentTo(to)
		if (to) setPendingInvite(to)
		await startSharing()
	}

	const submitText = async (text: string) => {
		if (composer.editPath) {
			await replaceTextItem(composer.editPath, text)
			return
		}
		const path = await stageTextItem(text)
		await handleFilesSelect([path], 'file')
	}

	const sentToRow = sentTo
		? targets.find((r) => sameTarget(r.target, sentTo))
		: null
	const inviteState = sentTo ? pairedInviteStatus[sentTo.endpointId] : undefined
	const sendingCount = live ? 1 : 0

	const title = (
		<PageTitle
			title={t('common:send')}
			badge={
				sendingCount ? (
					<Badge tone="info" lead="spinner">
						{t('common:sendPage.sendingCount', { count: sendingCount })}
					</Badge>
				) : null
			}
		/>
	)

	const tray = (
		<AddTrayBlock
			drag={drag}
			disabled={live || isLoading}
			onText={() => setComposer({ open: true, editPath: null })}
		/>
	)

	const mobileTargets = IS_PAIRING_CAPABLE ? (
		<div className="flex flex-col gap-2 lg:hidden">
			<span className="text-overline text-foreground-tertiary uppercase">
				{t('common:sendPage.sendTo')}
			</span>
			<div className="-mx-4 -mt-0.5 flex gap-2 overflow-x-auto px-4 pt-0.5 pb-1 [scrollbar-width:none]">
				{/* No device picked = the share link, so it reads as a choice too. */}
				<TargetChip
					icon={QrCode}
					label={t('common:sendPage.shareLink')}
					selected={target === null}
					onClick={() => setTarget(null)}
				/>
				{targets.map((row) => (
					<TargetChip
						key={`${row.target.kind}:${row.target.endpointId}`}
						icon={deviceGlyph(row.deviceType)}
						label={row.name}
						online={row.status !== 'offline'}
						selected={sameTarget(target, row.target)}
						disabled={!row.available}
						onClick={() =>
							setTarget(sameTarget(target, row.target) ? null : row.target)
						}
					/>
				))}
			</div>
		</div>
	) : null

	const toSendCard =
		items.length > 0 && !live ? (
			<Card>
				<div className="flex min-h-8 items-center justify-between">
					<h2 className="text-heading text-foreground">
						{t('common:sendPage.toSend')}
					</h2>
					<Button tone="ghost" size="sm" onClick={clearSelectedPath}>
						{t('common:sendPage.clear')}
					</Button>
				</div>
				<div className="flex flex-wrap gap-1.5">
					{items.map((item) => (
						<StagedChip
							key={item.path}
							lead={
								<Icon
									icon={
										item.kind === 'message'
											? Pencil
											: item.kind === 'folder'
												? Folder
												: FileGlyph
									}
									size="sm"
								/>
							}
							label={
								item.kind === 'message'
									? t('common:sendPage.messageChip', {
											text: textSnippet(item.text ?? '', 40),
										})
									: item.name
							}
							onClick={
								item.kind === 'message'
									? () => setComposer({ open: true, editPath: item.path })
									: undefined
							}
							removeLabel={t('common:sender.removeItem')}
							onRemove={() => removeSelectedPaths([item.path])}
						/>
					))}
				</div>
				{mobileTargets}
				<div className="flex items-center gap-3 border-line border-t pt-3">
					<span className="min-w-0 flex-1 truncate text-desc font-medium text-foreground-secondary tabular-nums">
						{stats}
					</span>
					<Button
						tone="primary"
						disabled={isLoading}
						onClick={() => void send(target)}
						icon={<Icon icon={LocationArrowFill} size="sm" />}
					>
						{t('common:send')}
					</Button>
				</div>
			</Card>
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

	const liveRow =
		live && sentTo ? (
			<ListRow
				trailMode="status"
				lead={
					<ItemLead
						kind={items[0]?.kind ?? 'file'}
						name={items[0]?.name}
						mimeType={mimeTypes[items[0]?.path ?? '']}
					/>
				}
				title={feedTitle(
					items.map((i) =>
						i.kind === 'message' ? t('common:sendPage.message') : i.name
					),
					t
				)}
				desc={
					isTransporting && transferProgress ? (
						[
							t('common:sendPage.toDevice', { name: sentToRow?.name ?? '' }),
							`${Math.round(transferProgress.percentage)}%`,
							formatEta(transferProgress)
								? t('common:sendPage.left', {
										time: formatEta(transferProgress),
									})
								: null,
						]
							.filter(Boolean)
							.join(' · ')
					) : (
						<span className="shimmer-text">
							{inviteState === 'failed'
								? t('common:sendPage.notDelivered')
								: t('common:sendPage.waitingFor', {
										name: sentToRow?.name ?? '',
									})}
						</span>
					)
				}
				below={
					isTransporting && transferProgress ? (
						<Progress value={transferProgress.percentage} />
					) : null
				}
				trail={
					<>
						{inviteState === 'failed' ? (
							<Badge tone="danger" lead="failed">
								{t('common:sendPage.failed')}
							</Badge>
						) : (
							<Badge tone="info" lead="spinner">
								{isTransporting
									? t('common:sendPage.sending')
									: t('common:sendPage.waiting')}
							</Badge>
						)}
						<IconButton
							label={t('common:sender.stopSharing')}
							onClick={() => void stopSharing()}
						>
							<Icon icon={StopFill} size="sm" />
						</IconButton>
					</>
				}
			/>
		) : null

	const feed =
		liveRow || records.length > 0 ? (
			<section className="flex min-h-0 flex-col gap-1">
				<SectionHeader
					title={t('common:sendPage.transfers')}
					meta={t('common:sendPage.today')}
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
				<div className="-mx-3 mt-1 flex flex-col gap-0.5">
					{liveRow}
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
		items.length === 0 && !live && records.length === 0 ? (
			<div className="flex flex-1 flex-col items-center justify-center gap-1 py-10 text-center">
				<span className="text-label text-foreground">
					{t('common:sendPage.emptyTitle')}
				</span>
				<span className="text-desc text-foreground-secondary">
					{t('common:sendPage.emptyDesc')}
				</span>
			</div>
		) : null

	return (
		<div className="flex min-h-0 min-w-0 flex-1">
			<main className="flex min-w-0 flex-1 flex-col gap-5 overflow-y-auto px-4 pt-[calc(1rem+var(--safe-area-top))] pb-6 sm:gap-7 sm:px-8 sm:pt-6">
				{title}
				<div className="flex flex-col gap-3">
					{tray}
					{toSendCard}
					{linkCard}
				</div>
				{feed}
				{empty}
			</main>
			<SendToPanel
				className="hidden lg:flex"
				rows={targets}
				selected={target}
				onSelect={setTarget}
				locked={live}
				canCreateLink={items.length > 0 && !live && !isLoading}
				onCreateLink={() => void send(null)}
			/>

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

function AddTrayBlock({
	drag,
	disabled,
	onText,
}: {
	drag: ReturnType<typeof useDragDrop>
	disabled: boolean
	onText: () => void
}) {
	return (
		<AddTray
			isDragActive={drag.isDragActive}
			disabled={disabled}
			onFiles={drag.addMoreFiles}
			onFolder={drag.addMoreFolders}
			onText={onText}
			dragProps={drag.dropzoneDragProps}
		/>
	)
}

/** "first item + N more" (DESIGN.md §6, transfers grouping). */
function feedTitle(
	names: string[],
	t: (k: string, o?: Record<string, unknown>) => string
) {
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
