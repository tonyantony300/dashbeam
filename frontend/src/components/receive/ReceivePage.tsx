import {
	ArrowDownToLine,
	BroadcastSignal,
	Check,
	ChevronDown,
	Copy,
	Folder,
	FolderOpen,
	Link as LinkIcon,
	ShieldCheck,
	StopFill,
} from '@gravity-ui/icons'
import { type ReactNode, useEffect, useMemo, useState } from 'react'
import { Link, useNavigate } from 'react-router-dom'
import { Badge } from '@/components/ds/badge'
import { Button, IconButton } from '@/components/ds/button'
import { Icon } from '@/components/ds/icon'
import { ListRow } from '@/components/ds/list-row'
import { PageTitle } from '@/components/ds/page'
import { Progress } from '@/components/ds/progress'
import { SectionHeader } from '@/components/ds/section-header'
import { Segmented } from '@/components/ds/segmented'
import { Tile } from '@/components/ds/tile'
import { ItemLead } from '@/components/send/file-icon'
import { saveMessageText } from '@/components/receiver/ReceivedMessageDialog'
import { useReceiverContext } from '@/components/receiver/ReceiverProvider'
import {
	Dialog,
	DialogClose,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from '@/components/ui/dialog'
import { Menu, MenuItem, MenuPopup, MenuTrigger } from '@/components/ui/menu'
import { toastManager } from '@/components/ui/toast'
import { usePairedInviteActions } from '@/hooks/usePairedInviteActions'
import {
	formatClock,
	formatEta,
	useRecentTransfers,
} from '@/hooks/useRecentTransfers'
import { useTranslation } from '@/i18n'
import { deviceGlyph } from '@/lib/device-glyph'
import { handleExternalLinkClick } from '@/lib/openExternalUrl'
import {
	type Discoverability,
	getDiscoverability,
	isTextInvite,
	type PairedDevice,
	setDiscoverability,
} from '@/lib/pairing-api'
import { IS_NEARBY_CAPABLE, IS_PAIRING_CAPABLE, IS_TAURI } from '@/lib/platform'
import { revealItemInDir } from '@/lib/platform-api'
import { formatReceiveSavePath } from '@/lib/receive-save-path'
import { linkifyText } from '@/lib/text-item'
import {
	resolvePeerLabel,
	summarizeTransferItems,
	type TransferRecord,
} from '@/lib/transfer-history'
import { transferOpenTarget } from '@/lib/transfer-history-api'
import { cn, copyTextToClipboard, formatFileSize } from '@/lib/utils'
import { usePairedInviteStore } from '@/store/paired-invite-store'
import { usePairingDataStore } from '@/store/pairing-data-store'
import {
	type ReceivedMessage,
	useReceivedMessageStore,
} from '@/store/received-message-store'

/**
 * Receive, option A "inbox feed" (DESIGN.md §6): Requests as cards, the
 * Received feed and a "This device" panel. Mobile moves visibility into the
 * header and the link field under the title.
 */
export function ReceivePage({ visible }: { visible: boolean }) {
	const { t } = useTranslation()
	const thisDevice = usePairingDataStore((s) => s.thisDevice)
	const receiver = useReceiverContext()
	const {
		ticket,
		isReceiving,
		isTransporting,
		isCompleted,
		savePath,
		alertDialog,
		transferProgress,
		fileNames,
		handleTicketChange,
		handleBrowseFolder,
		handleReceive,
		closeAlert,
		resetForNewTransfer,
	} = receiver
	const devices = usePairingDataStore((s) => s.devices)
	const invite = usePairedInviteStore((s) => s.invite)
	const messages = useReceivedMessageStore((s) => s.queue)
	const { records, refresh } = useRecentTransfers('receive')
	const visibility = useVisibility(visible)

	// A finished receive becomes a row in the feed.
	useEffect(() => {
		if (!isCompleted) return
		void refresh()
		void resetForNewTransfer()
	}, [isCompleted, refresh, resetForNewTransfer])

	const requestCount = (invite ? 1 : 0) + messages.length
	const live = isReceiving && !isCompleted

	const requests =
		requestCount > 0 ? (
			<section className="flex flex-col gap-3">
				<SectionHeader
					title={t('common:receivePage.requests')}
					meta={t('common:receivePage.waitingCount', { count: requestCount })}
				/>
				{invite ? <InviteCard devices={devices} /> : null}
				{messages.map((message) => (
					<MessageCard key={message.id} message={message} devices={devices} />
				))}
			</section>
		) : null

	const liveRow = live ? (
		<ListRow
			trailMode="status"
			lead={
				<ItemLead
					kind={fileNames.length > 1 ? 'folder' : 'file'}
					name={fileNames[0]}
				/>
			}
			title={
				fileNames.length > 1
					? t('common:sendPage.andMore', {
							first: fileNames[0],
							count: fileNames.length - 1,
						})
					: (fileNames[0] ?? t('common:receivePage.incoming'))
			}
			desc={
				isTransporting && transferProgress ? (
					[
						`${Math.round(transferProgress.percentage)}%`,
						formatEta(transferProgress)
							? t('common:sendPage.left', { time: formatEta(transferProgress) })
							: null,
					]
						.filter(Boolean)
						.join(' · ')
				) : (
					<span className="shimmer-text">
						{t('common:receivePage.connecting')}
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
					<Badge tone="info" lead="spinner">
						{t('common:receivePage.receiving')}
					</Badge>
					<IconButton
						label={t('common:receiver.stopReceiving')}
						onClick={() => void resetForNewTransfer()}
					>
						<Icon icon={StopFill} size="sm" />
					</IconButton>
				</>
			}
		/>
	) : null

	const feed =
		liveRow || records.length > 0 ? (
			<section className="flex flex-col gap-1">
				<FeedHeader />
				<div className="-mx-3 mt-1 flex flex-col gap-0.5">
					{liveRow}
					{records.map((record) => (
						<ReceivedRow key={record.id} record={record} devices={devices} />
					))}
				</div>
			</section>
		) : null

	const empty =
		!requests && !feed ? (
			<div className="flex flex-1 flex-col items-center justify-center gap-3 py-10 text-center">
				<Tile size="lg">
					<Icon icon={ArrowDownToLine} size="lg" />
				</Tile>
				<div className="flex flex-col gap-1">
					<span className="text-label text-foreground">
						{t('common:receivePage.emptyTitle')}
					</span>
					<span className="text-desc text-foreground-secondary">
						{visibility.value === 'off'
							? t('common:receivePage.emptyHidden')
							: t('common:receivePage.emptyDesc')}
					</span>
				</div>
			</div>
		) : null

	const linkField = (
		<LinkField
			value={ticket}
			onChange={handleTicketChange}
			onReceive={() => void handleReceive()}
			disabled={live}
		/>
	)

	return (
		<div className="flex min-h-0 min-w-0 flex-1">
			<main className="flex min-w-0 flex-1 flex-col gap-5 overflow-y-auto px-4 pt-[calc(1rem+var(--safe-area-top))] pb-6 sm:gap-7 sm:px-8 sm:pt-6">
				{/* The tab bar / rail already says Receive: the title names this
				    device, the one others send to. */}
				<PageTitle
					title={thisDevice?.display_name || t('common:receive')}
					badge={
						live ? (
							<Badge tone="info" lead="spinner">
								{t('common:receivePage.receivingCount', { count: 1 })}
							</Badge>
						) : null
					}
					actions={
						IS_NEARBY_CAPABLE ? (
							<VisibilityMenu
								className="lg:hidden"
								value={visibility.value}
								onChange={visibility.set}
							/>
						) : null
					}
				/>
				<div className="-mt-1 lg:hidden">{linkField}</div>
				{requests}
				{feed}
				{empty}
			</main>

			<aside className="hidden w-[320px] shrink-0 flex-col gap-5 overflow-y-auto border-line border-s bg-sidebar px-5 py-6 lg:flex">
				<h2 className="text-heading text-foreground">
					{t('common:receivePage.thisDevice')}
				</h2>
				{IS_NEARBY_CAPABLE ? (
					<PanelField label={t('common:receivePage.whoCanFind')}>
						<Segmented
							width="full"
							label={t('common:receivePage.whoCanFind')}
							value={visibility.value}
							disabled={visibility.saving}
							onChange={visibility.set}
							options={VISIBILITY_OPTIONS.map((o) => ({
								value: o.value,
								label: t(o.labelKey),
							}))}
						/>
					</PanelField>
				) : null}
				<PanelField label={t('common:receivePage.haveLink')}>
					{linkField}
				</PanelField>
				<PanelField label={t('common:receivePage.saveTo')}>
					<div className="-mx-1 flex items-center gap-3 px-1">
						<Tile>
							<Icon icon={Folder} />
						</Tile>
						<div className="flex min-w-0 flex-1 flex-col gap-0.5">
							<span className="truncate text-label text-foreground">
								{folderName(savePath) || t('common:receivePage.downloads')}
							</span>
							<span className="truncate text-desc text-foreground-secondary">
								{(savePath && formatReceiveSavePath(savePath)) ||
									t('common:receiver.noFolderSelected')}
							</span>
						</div>
						<Button
							tone="ghost"
							size="sm"
							disabled={live}
							onClick={() => void handleBrowseFolder()}
						>
							{t('common:receivePage.change')}
						</Button>
					</div>
				</PanelField>
				{IS_PAIRING_CAPABLE ? <TrustedCard devices={devices} /> : null}
			</aside>

			<Dialog open={alertDialog.isOpen} onOpenChange={closeAlert}>
				<DialogContent>
					<DialogHeader>
						<DialogTitle>{alertDialog.title}</DialogTitle>
						<DialogDescription>{alertDialog.description}</DialogDescription>
					</DialogHeader>
					<DialogFooter>
						<DialogClose
							onClick={closeAlert}
							render={<Button>{t('common:ok')}</Button>}
						/>
					</DialogFooter>
				</DialogContent>
			</Dialog>
		</div>
	)
}

const VISIBILITY_OPTIONS: { value: Discoverability; labelKey: string }[] = [
	{ value: 'everyone', labelKey: 'common:receivePage.everyone' },
	{ value: 'paired-only', labelKey: 'common:receivePage.paired' },
	{ value: 'off', labelKey: 'common:receivePage.off' },
]

function useVisibility(active: boolean) {
	const { t } = useTranslation()
	const [value, setValue] = useState<Discoverability>('everyone')
	const [saving, setSaving] = useState(false)
	useEffect(() => {
		if (!IS_NEARBY_CAPABLE || !active) return
		let disposed = false
		getDiscoverability()
			.then((current) => !disposed && setValue(current))
			.catch((error) => console.error('Failed to get discoverability:', error))
		return () => {
			disposed = true
		}
	}, [active])
	const set = async (next: Discoverability) => {
		const previous = value
		setValue(next)
		setSaving(true)
		try {
			await setDiscoverability(next)
		} catch (error) {
			setValue(previous)
			toastManager.add({
				title: t('common:settings.devices.nearby.discoverabilityTitle'),
				description: String(error),
				type: 'error',
			})
		} finally {
			setSaving(false)
		}
	}
	return { value, saving, set: (next: Discoverability) => void set(next) }
}

function VisibilityMenu({
	value,
	onChange,
	className,
}: {
	value: Discoverability
	onChange: (value: Discoverability) => void
	className?: string
}) {
	const { t } = useTranslation()
	const current = VISIBILITY_OPTIONS.find((o) => o.value === value)
	return (
		<Menu>
			<MenuTrigger
				render={
					<Button
						tone="ghost"
						size="sm"
						className={className}
						icon={<Icon icon={BroadcastSignal} size="sm" />}
					/>
				}
			>
				{current ? t(current.labelKey) : null}
				<Icon icon={ChevronDown} size="xs" />
			</MenuTrigger>
			<MenuPopup align="end">
				{VISIBILITY_OPTIONS.map((option) => (
					<MenuItem key={option.value} onClick={() => onChange(option.value)}>
						<span className="flex-1">{t(option.labelKey)}</span>
						{option.value === value ? <Icon icon={Check} size="sm" /> : null}
					</MenuItem>
				))}
			</MenuPopup>
		</Menu>
	)
}

function PanelField({
	label,
	children,
}: {
	label: string
	children: ReactNode
}) {
	return (
		<div className="flex flex-col gap-2">
			<span className="text-desc font-medium text-foreground-secondary">
				{label}
			</span>
			{children}
		</div>
	)
}

function LinkField({
	value,
	onChange,
	onReceive,
	disabled,
}: {
	value: string
	onChange: (value: string) => void
	onReceive: () => void
	disabled?: boolean
}) {
	const { t } = useTranslation()
	return (
		<form
			className="flex h-10 items-center gap-2 rounded-md border border-line bg-raised ps-3 pe-1 focus-within:border-foreground focus-within:ring-2 focus-within:ring-foreground-tertiary/20"
			onSubmit={(event) => {
				event.preventDefault()
				if (value.trim()) onReceive()
			}}
		>
			<Icon icon={LinkIcon} size="sm" className="text-foreground-tertiary" />
			<input
				value={value}
				disabled={disabled}
				onChange={(event) => onChange(event.target.value)}
				placeholder={t('common:receivePage.pastePlaceholder')}
				aria-label={t('common:receivePage.pastePlaceholder')}
				className="min-w-0 flex-1 bg-transparent text-label font-normal text-foreground outline-none placeholder:text-foreground-tertiary"
				spellCheck={false}
				autoCapitalize="off"
				autoCorrect="off"
			/>
			<Button
				type="submit"
				tone="secondary"
				size="sm"
				disabled={disabled || !value.trim()}
			>
				{t('common:receivePage.receive')}
			</Button>
		</form>
	)
}

function FeedHeader() {
	const { t } = useTranslation()
	const navigate = useNavigate()
	return (
		<SectionHeader
			title={t('common:receivePage.received')}
			meta={t('common:sendPage.today')}
			actions={
				IS_TAURI ? (
					<Button tone="ghost" size="sm" onClick={() => navigate('/history')}>
						{t('common:sendPage.allHistory')}
					</Button>
				) : null
			}
		/>
	)
}

/** Request card: device tile, who + what, badge, body and actions. */
function IncomingCard({
	tone,
	lead,
	title,
	desc,
	badge,
	body,
	actions,
}: {
	tone: 'info' | 'neutral'
	lead: ReactNode
	title: ReactNode
	desc: ReactNode
	badge?: ReactNode
	body?: ReactNode
	actions: ReactNode
}) {
	return (
		<article
			className={cn(
				'flex flex-col gap-3 rounded-xl border bg-raised p-4 shadow-card',
				tone === 'info' ? 'border-info' : 'border-line'
			)}
		>
			<div className="flex items-start gap-3">
				{lead}
				<div className="flex min-w-0 flex-1 flex-col gap-0.5">
					<span className="truncate text-label text-foreground">{title}</span>
					<span className="truncate text-desc text-foreground-secondary">
						{desc}
					</span>
				</div>
				{badge}
			</div>
			{body}
			<div className="flex flex-wrap items-center justify-end gap-2">
				{actions}
			</div>
		</article>
	)
}

function findDevice(devices: PairedDevice[], endpointId: string | null) {
	if (!endpointId) return undefined
	return devices.find(
		(d) => d.endpoint_id.toLowerCase() === endpointId.toLowerCase()
	)
}

function InviteCard({ devices }: { devices: PairedDevice[] }) {
	const { t } = useTranslation()
	const invite = usePairedInviteStore((s) => s.invite)
	const { accept, decline, trustAndAccept } = usePairedInviteActions()
	if (!invite) return null
	const device = findDevice(devices, invite.remote_endpoint_id)
	const name = device?.display_name || invite.sender_name
	const isText = isTextInvite(invite)
	const what = isText
		? t('common:receivePage.wantsToSendMessage')
		: invite.total_size > 0
			? t('common:receivePage.wantsToSend', {
					count: invite.file_count,
					size: formatFileSize(invite.total_size),
				})
			: t('common:receivePage.wantsToSendCount', { count: invite.file_count })
	const trusted = device?.trusted === true
	return (
		<IncomingCard
			tone="info"
			lead={
				<Tile presence={device?.online === false ? 'offline' : 'online'}>
					<Icon icon={deviceGlyph(device?.device_type)} />
				</Tile>
			}
			title={name}
			desc={what}
			badge={
				trusted ? null : (
					<Badge tone="warning">{t('common:receivePage.notTrusted')}</Badge>
				)
			}
			body={
				isText && invite.text_preview ? (
					<MessageText text={invite.text_preview} clamp />
				) : null
			}
			actions={
				<>
					<Button tone="danger" size="sm" onClick={decline}>
						{t('common:receivePage.decline')}
					</Button>
					{trusted ? null : (
						<Button
							tone="secondary"
							size="sm"
							className="max-sm:hidden"
							onClick={() => void trustAndAccept()}
							icon={<Icon icon={ShieldCheck} size="sm" />}
						>
							{t('common:receivePage.trustAndAccept')}
						</Button>
					)}
					<Button
						size="sm"
						className={trusted ? undefined : 'max-sm:hidden'}
						onClick={() => void accept()}
						icon={<Icon icon={Check} size="sm" />}
					>
						{t('common:receivePage.accept')}
					</Button>
					{/* Phones join Accept and Trust & accept in one split button. */}
					{trusted ? null : (
						<AcceptSplitButton
							className="sm:hidden"
							onAccept={() => void accept()}
							onTrustAndAccept={() => void trustAndAccept()}
						/>
					)}
				</>
			}
		/>
	)
}

function AcceptSplitButton({
	onAccept,
	onTrustAndAccept,
	className,
}: {
	onAccept: () => void
	onTrustAndAccept: () => void
	className?: string
}) {
	const { t } = useTranslation()
	return (
		<div className={cn('inline-flex', className)}>
			<Button size="sm" className="rounded-e-none" onClick={onAccept}>
				{t('common:receivePage.accept')}
			</Button>
			<Menu>
				<MenuTrigger
					render={
						<Button
							size="sm"
							aria-label={t('common:receivePage.moreAcceptOptions')}
							className="rounded-s-none border-s border-s-primary-foreground/20 px-2"
						/>
					}
				>
					<Icon icon={ChevronDown} size="sm" />
				</MenuTrigger>
				<MenuPopup align="end" side="top">
					<MenuItem onClick={onAccept}>
						<Icon icon={Check} size="sm" />
						<span className="flex flex-col">
							<span className="text-label text-foreground">
								{t('common:receivePage.acceptOnce')}
							</span>
							<span className="text-caption text-foreground-tertiary">
								{t('common:receivePage.acceptOnceDesc')}
							</span>
						</span>
					</MenuItem>
					<MenuItem onClick={onTrustAndAccept}>
						<Icon icon={ShieldCheck} size="sm" />
						<span className="flex flex-col">
							<span className="text-label text-foreground">
								{t('common:receivePage.trustAndAccept')}
							</span>
							<span className="text-caption text-foreground-tertiary">
								{t('common:receivePage.trustAndAcceptDesc')}
							</span>
						</span>
					</MenuItem>
				</MenuPopup>
			</Menu>
		</div>
	)
}

function MessageCard({
	message,
	devices,
}: {
	message: ReceivedMessage
	devices: PairedDevice[]
}) {
	const { t } = useTranslation()
	const [copied, setCopied] = useState(false)
	const device = findDevice(devices, message.endpointId)
	const name =
		device?.display_name ||
		message.senderName ||
		t('common:receiver.message.titleUnknown')
	const dismiss = () =>
		useReceivedMessageStore.setState((state) => ({
			queue: state.queue.filter((m) => m.id !== message.id),
		}))
	const copy = async () => {
		try {
			await copyTextToClipboard(message.text)
			setCopied(true)
			window.setTimeout(() => setCopied(false), 2000)
		} catch {
			toastManager.add({ title: t('common:errors.copyFailed'), type: 'error' })
		}
	}
	return (
		<IncomingCard
			tone="info"
			lead={
				<Tile
					presence={device ? (device.online ? 'online' : 'offline') : 'none'}
				>
					<Icon icon={deviceGlyph(device?.device_type)} />
				</Tile>
			}
			title={name}
			desc={t('common:receivePage.sentMessage')}
			badge={
				<Badge tone="info" lead="dot">
					{t('common:receivePage.new')}
				</Badge>
			}
			body={<MessageText text={message.text} />}
			actions={
				<>
					<Button tone="ghost" size="sm" onClick={dismiss}>
						{t('common:receivePage.dismiss')}
					</Button>
					<Button
						tone="secondary"
						size="sm"
						onClick={() => void saveMessageText(message.text, t)}
						icon={<Icon icon={ArrowDownToLine} size="sm" />}
					>
						{t('common:receivePage.saveTxt')}
					</Button>
					<Button
						tone="secondary"
						size="sm"
						onClick={() => void copy()}
						icon={<Icon icon={copied ? Check : Copy} size="sm" />}
					>
						{copied
							? t('common:receiver.message.copied')
							: t('common:receivePage.copy')}
					</Button>
				</>
			}
		/>
	)
}

/** Received text on a surface block; keeps line breaks, links in info blue. */
function MessageText({ text, clamp }: { text: string; clamp?: boolean }) {
	const segments = useMemo(() => linkifyText(text), [text])
	return (
		<div
			dir="auto"
			className={cn(
				'wrap-anywhere select-text whitespace-pre-wrap rounded-lg bg-surface px-3.5 py-3 text-label font-normal text-foreground leading-normal',
				clamp ? 'line-clamp-3' : 'max-h-60 overflow-y-auto'
			)}
		>
			{segments.map((segment, index) =>
				segment.type === 'link' ? (
					<a
						// biome-ignore lint/suspicious/noArrayIndexKey: segments never reorder
						key={index}
						href={segment.value}
						target="_blank"
						rel="noopener noreferrer"
						className="text-info underline underline-offset-2"
						onClick={(event) => handleExternalLinkClick(event, segment.value)}
					>
						{segment.value}
					</a>
				) : (
					segment.value
				)
			)}
		</div>
	)
}

function ReceivedRow({
	record,
	devices,
}: {
	record: TransferRecord
	devices: PairedDevice[]
}) {
	const { t } = useTranslation()
	const summary = summarizeTransferItems(record)
	const title =
		summary.kind === 'message'
			? t('common:sendPage.message')
			: summary.kind === 'named'
				? summary.name
				: t('common:sendPage.itemCount', {
						count:
							summary.kind === 'counted' ? summary.count : record.itemCount,
					})
	const peer = resolvePeerLabel(record, devices)
	const done = record.status === 'completed'
	const failed = record.status === 'failed' || record.status === 'interrupted'
	const desc = [
		peer ? t('common:receivePage.fromDevice', { name: peer }) : null,
		record.itemCount > 1
			? t('common:sendPage.itemCount', { count: record.itemCount })
			: null,
		failed && record.error ? record.error : null,
		!failed && record.payloadBytes ? formatFileSize(record.payloadBytes) : null,
		formatClock(record.endedAt ?? record.startedAt),
	]
		.filter(Boolean)
		.join(' · ')
	const open = async () => {
		try {
			const path = await transferOpenTarget(record.id)
			if (path) await revealItemInDir(path)
			else
				toastManager.add({
					title: t('common:history.row.openFailed'),
					type: 'error',
				})
		} catch {
			toastManager.add({
				title: t('common:history.row.openFailed'),
				type: 'error',
			})
		}
	}
	return (
		<ListRow
			trailMode="status"
			lead={
				<ItemLead
					kind={
						summary.kind === 'message'
							? 'message'
							: record.pathType === 'directory' || record.itemCount > 1
								? 'folder'
								: 'file'
					}
					name={record.rootName}
				/>
			}
			title={title}
			desc={desc}
			trail={
				<>
					{done ? (
						<Badge tone="success" lead="done">
							{t('common:receivePage.saved')}
						</Badge>
					) : failed ? (
						<Badge tone="danger" lead="failed">
							{t('common:sendPage.failed')}
						</Badge>
					) : (
						<Badge>{t('common:sendPage.stopped')}</Badge>
					)}
					{done && summary.kind !== 'message' ? (
						<IconButton
							label={t('common:receivePage.showInFolder')}
							onClick={() => void open()}
						>
							<Icon icon={FolderOpen} size="sm" />
						</IconButton>
					) : null}
				</>
			}
		/>
	)
}

/**
 * Trusted devices skip the request. Trust is set per device today, so this
 * card lists them and links to manage; the designed global switch needs a
 * setting the app doesn't have yet.
 */
function TrustedCard({ devices }: { devices: PairedDevice[] }) {
	const { t } = useTranslation()
	const trusted = devices.filter((d) => d.trusted)
	return (
		<div className="mt-auto flex items-center gap-3 rounded-lg border border-line bg-raised p-4">
			<Tile>
				<Icon icon={ShieldCheck} />
			</Tile>
			<div className="flex min-w-0 flex-1 flex-col gap-0.5">
				<span className="truncate text-label text-foreground">
					{t('common:receivePage.autoAcceptTrusted')}
				</span>
				<span className="truncate text-desc text-foreground-secondary">
					{trusted.length
						? trusted.map((d) => d.display_name).join(', ')
						: t('common:receivePage.noTrusted')}
				</span>
			</div>
			<Link
				to="/settings/devices"
				className="shrink-0 rounded-xs px-2 py-1 text-desc font-medium text-foreground-secondary hover:bg-surface hover:text-foreground"
			>
				{t('common:receivePage.manage')}
			</Link>
		</div>
	)
}

function folderName(path: string | null): string {
	const trimmed = (path ?? '').replace(/[\\/]+$/, '')
	return trimmed.split(/[\\/]/).pop() ?? ''
}
