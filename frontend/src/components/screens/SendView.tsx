import type { DOMAttributes, ReactNode } from 'react'
import { ScreenShell } from '@/components/layouts/ScreenShell'
import { TextMorph } from '@/components/motion/text-morph'
import type { DeviceRef } from '@/components/sections/DeviceIcon'
import { DropTarget } from '@/components/sections/DropTarget'
import {
	type RecipientItem,
	RecipientList,
} from '@/components/sections/RecipientList'
import {
	type Recipient,
	RecipientProgress,
} from '@/components/sections/RecipientProgress'
import { type Item, SelectionCard } from '@/components/sections/SelectionCard'
import { ShareLink } from '@/components/sections/ShareLink'
import { StatusNotice } from '@/components/sections/StatusNotice'
import { UndoSend } from '@/components/sections/UndoSend'
import { Button } from '@/components/ui/button'
import {
	Drawer,
	DrawerPanel,
	DrawerPopup,
	DrawerTitle,
} from '@/components/ui/drawer'
import { useTranslation } from '@/i18n'

/** idle: nothing picked · picked: files chosen · sending/sent/failed: per-recipient progress · link: someone downloading from the link */
export type SendStage =
	| 'idle'
	| 'picked'
	| 'sending'
	| 'sent'
	| 'failed'
	| 'link'

export interface SendViewProps {
	stage: SendStage
	/** Opens the history page (the clock button, drawn by ScreenShell). */
	onHistory: () => void

	/** What is picked; null until files or a folder are chosen. */
	selection: { title: string; total: string; items: Item[] } | null
	onChooseFiles: () => void
	onChooseFolder: () => void
	/** Drag-and-drop handlers for the drop target. */
	dropProps?: DOMAttributes<HTMLElement>

	/** Who to send to, already grouped and sorted. */
	myDevices: RecipientItem[]
	contacts: RecipientItem[]
	nearby: RecipientItem[]
	/** Multi-select mode and the ticked recipient ids. */
	selecting: boolean
	onSelectingChange: (selecting: boolean) => void
	selected: string[]
	/** Tap a recipient: sends at once in normal mode, ticks it in multi-select. */
	onRecipientTap: (id: string) => void
	/** Multi-select: send to every ticked recipient. */
	onSendSelected: () => void
	/** "Pair a device", the one pairing entry. */
	onPairDevice: () => void
	/** "Send with a link or QR", the last row of the list. */
	onSomeoneElse: () => void

	/** A device that was offline when tapped; its send is queued. */
	offline: { id: string; name: string } | null
	onCancelOffline: (id: string) => void

	/** Undo window after a single tap-to-send; null when none is pending. */
	undo: { device: DeviceRef; what: string; secondsLeft: number } | null
	onUndo: () => void

	/** Per-recipient progress for sending, sent, failed and link stages. */
	progress: Recipient[]
	/** Link stage only: the person on the other end has finished. */
	linkDone: boolean
	onRetry: () => void
	/** Sent, failed or link finished: back to the start. */
	onDone: () => void
	/** Sent or link finished: back to the start and open the picker. */
	onSendMore: () => void
	/** Sending (or link stage still running): stop. */
	onCancelSend: () => void

	/** A share error, shown until closed. */
	notice: { title: string; description?: string } | null
	onCloseNotice: () => void
	/** A send that stopped before delivery, offered for resume. */
	unfinished: { name: string } | null
	onResumeUnfinished: () => void
	firewallHint: boolean
	onDismissFirewallHint: () => void
	onFirewallHelp: () => void

	/** Link / QR share sheet. */
	linkOpen: boolean
	onLinkOpenChange: (open: boolean) => void
	/** Null until the share has a ticket. */
	linkUrl: string | null
	onStopLink: () => void
	onCopyLink: () => void

	/** Queued sends (WaitingSends), shown at the top of the screen. */
	waiting?: ReactNode
}

/** The Send screen as a plain view: all state and actions come in as props. */
export function SendView(props: SendViewProps) {
	const { t } = useTranslation()
	const {
		stage,
		onHistory,
		selection,
		onChooseFiles,
		onChooseFolder,
		dropProps,
		myDevices,
		contacts,
		nearby,
		selecting,
		onSelectingChange,
		selected,
		onRecipientTap,
		onSendSelected,
		onPairDevice,
		onSomeoneElse,
		offline,
		onCancelOffline,
		undo,
		onUndo,
		progress,
		linkDone,
		onRetry,
		onDone,
		onSendMore,
		onCancelSend,
		notice,
		onCloseNotice,
		unfinished,
		onResumeUnfinished,
		firewallHint,
		onDismissFirewallHint,
		onFirewallHelp,
		linkOpen,
		onLinkOpenChange,
		linkUrl,
		onStopLink,
		onCopyLink,
		waiting,
	} = props

	const progressing =
		stage === 'sending' ||
		stage === 'sent' ||
		stage === 'failed' ||
		stage === 'link'
	const title =
		stage === 'link'
			? t('common:sendScreen.linkTitle')
			: stage === 'sending'
				? t('common:sendScreen.sending')
				: stage === 'sent'
					? t('common:sendScreen.sent')
					: stage === 'failed'
						? t('common:sendScreen.failedTitle')
						: t('common:sendScreen.title')

	// One primary action per state. Idle and picked (tap-to-send) need none.
	const footer = undo ? null : stage === 'picked' && selecting ? (
		<Button size="lg" disabled={!selected.length} onClick={onSendSelected}>
			<TextMorph as="span">
				{t('common:sendScreen.sendToCount', { count: selected.length })}
			</TextMorph>
		</Button>
	) : stage === 'sending' || (stage === 'link' && !linkDone) ? (
		<Button size="lg" variant="ghost" onClick={onCancelSend}>
			{stage === 'link'
				? t('common:sendScreen.stopSharing')
				: t('common:sendScreen.cancel')}
		</Button>
	) : stage === 'failed' ? (
		<>
			<Button size="lg" onClick={onRetry}>
				{t('common:sendScreen.retry')}
			</Button>
			<Button size="lg" variant="secondary" onClick={onDone}>
				{t('common:sendScreen.done')}
			</Button>
		</>
	) : stage === 'sent' || stage === 'link' ? (
		<>
			<Button size="lg" onClick={onDone}>
				{t('common:sendScreen.done')}
			</Button>
			<Button size="lg" variant="secondary" onClick={onSendMore}>
				{t('common:sendScreen.sendMore')}
			</Button>
		</>
	) : undefined

	return (
		<>
			<ScreenShell title={title} history={onHistory} action={footer}>
				{waiting}
				{notice && (
					<StatusNotice
						tone="error"
						title={notice.title}
						action={
							<Button size="sm" variant="ghost" onClick={onCloseNotice}>
								{t('common:ok')}
							</Button>
						}
					>
						{notice.description}
					</StatusNotice>
				)}
				{unfinished && !progressing && (
					<StatusNotice
						tone="warning"
						title={t('common:sendScreen.unfinishedTitle')}
						action={
							<Button size="sm" variant="ghost" onClick={onResumeUnfinished}>
								{t('common:sender.unfinished.resume')}
							</Button>
						}
					>
						{t('common:sendScreen.unfinishedBody', { name: unfinished.name })}
					</StatusNotice>
				)}
				{offline && !progressing && (
					<StatusNotice
						tone="info"
						title={t('common:sendScreen.offlineTitle', { name: offline.name })}
						action={
							<Button
								size="sm"
								variant="ghost"
								onClick={() => onCancelOffline(offline.id)}
							>
								{t('common:sendScreen.cancel')}
							</Button>
						}
					/>
				)}

				{progressing ? (
					<>
						<RecipientProgress recipients={progress} />
						{firewallHint && (
							<StatusNotice
								tone="info"
								title={t('common:sendScreen.firewallHintTitle')}
								action={
									<>
										<Button
											size="sm"
											variant="ghost"
											onClick={onDismissFirewallHint}
										>
											{t('common:sendScreen.firewallHintDismiss')}
										</Button>
										<Button size="sm" variant="ghost" onClick={onFirewallHelp}>
											{t('common:sendScreen.firewallHintHelp')}
										</Button>
									</>
								}
							>
								{t('common:sendScreen.firewallHintBody')}
							</StatusNotice>
						)}
						{stage === 'sending' && (
							<p className="text-center text-muted-foreground text-xs">
								{t('common:sendScreen.keepsGoing')}
							</p>
						)}
						{stage === 'link' && !linkDone && (
							<p className="text-center text-muted-foreground text-xs">
								{t('common:sendScreen.keepOpenLink')}
							</p>
						)}
					</>
				) : (
					<>
						{selection && (
							<SelectionCard
								title={selection.title}
								total={selection.total}
								items={selection.items}
							/>
						)}
						<DropTarget
							compact={!!selection}
							onFiles={onChooseFiles}
							onFolder={onChooseFolder}
							dragProps={dropProps}
						/>
						<RecipientList
							myDevices={myDevices}
							contacts={contacts}
							nearby={nearby}
							canSelect={!!selection}
							selecting={selecting}
							onSelectingChange={onSelectingChange}
							selected={selected}
							onTap={onRecipientTap}
							onPair={onPairDevice}
							onSomeoneElse={onSomeoneElse}
						/>
					</>
				)}

				{undo && (
					<div className="mt-auto">
						<UndoSend
							device={undo.device}
							what={undo.what}
							secondsLeft={undo.secondsLeft}
							onUndo={onUndo}
						/>
					</div>
				)}
			</ScreenShell>

			<Drawer open={linkOpen} onOpenChange={onLinkOpenChange}>
				<DrawerPopup showBar>
					<DrawerPanel className="flex flex-col gap-4">
						<DrawerTitle>{t('common:sendScreen.linkSheetTitle')}</DrawerTitle>
						{linkUrl && (
							<ShareLink
								url={linkUrl}
								onCopy={onCopyLink}
								note={t('common:sendScreen.keepOpenLink')}
							/>
						)}
						<div className="flex gap-2 *:flex-1 *:rounded-full">
							<Button size="lg" variant="secondary" onClick={onStopLink}>
								{t('common:sendScreen.stopSharing')}
							</Button>
							<Button size="lg" disabled={!linkUrl} onClick={onCopyLink}>
								{t('common:sendScreen.copyLink')}
							</Button>
						</div>
					</DrawerPanel>
				</DrawerPopup>
			</Drawer>
		</>
	)
}
