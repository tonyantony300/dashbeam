import type { DOMAttributes, ReactNode } from 'react'
import { ScreenShell } from '@/components/layouts/ScreenShell'
import { TextMorph } from '@/components/motion/text-morph'
import { DropTarget } from '@/components/sections/DropTarget'
import { type RowTone, toneText } from '@/components/sections/ListRow'
import {
	type RecipientItem,
	RecipientList,
} from '@/components/sections/RecipientList'
import {
	type Recipient,
	RecipientProgress,
} from '@/components/sections/RecipientProgress'
import { SectionHeading } from '@/components/sections/SectionHeading'
import { type Item, SelectionCard } from '@/components/sections/SelectionCard'
import { ShareLink } from '@/components/sections/ShareLink'
import { StatusNotice } from '@/components/sections/StatusNotice'
import { Button } from '@/components/ui/button'
import {
	Drawer,
	DrawerPanel,
	DrawerPopup,
	DrawerTitle,
} from '@/components/ui/drawer'
import { useTranslation } from '@/i18n'
import { cn } from '@/lib/utils'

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
	/** Ticked recipient ids. */
	selected: string[]
	/** Ticks or unticks a recipient. */
	onRecipientTap: (id: string) => void
	/** Sends to every ticked recipient (joins the live send when there is one). */
	onSendSelected: () => void
	/** "Pair a device", the one pairing entry. */
	onPairDevice: () => void
	/** "Send with a link or QR", the last row of the list. */
	onSomeoneElse: () => void

	/** A device that was offline when sent to; its send is queued. */
	offline: { id: string; name: string } | null
	onCancelOffline: (id: string) => void

	/** Per-recipient progress for sending, sent, failed and link stages. */
	progress: Recipient[]
	/** Link stage only: the person on the other end has finished. */
	linkDone: boolean
	onRetry: () => void
	/** Sent, failed or link finished: clear the transfer. */
	onDone: () => void
	/** Sent or link finished: clear the transfer and open the picker. */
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
	/** Today's transfers (a HistoryList), under the current one. */
	today?: ReactNode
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
		selected,
		onRecipientTap,
		onSendSelected,
		onPairDevice,
		onSomeoneElse,
		offline,
		onCancelOffline,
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
		today,
	} = props

	const progressing =
		stage === 'sending' ||
		stage === 'sent' ||
		stage === 'failed' ||
		stage === 'link'
	const count = (tone: Recipient['tone']) =>
		progress.filter((r) => r.tone === tone).length

	// The title stays "Send"; what is happening is a badge beside it.
	const badge: { text: string; tone: RowTone } | null =
		stage === 'sending'
			? {
					text: t('common:sendScreen.badgeSending', {
						count: progress.length - count('success') - count('error'),
					}),
					tone: 'muted',
				}
			: stage === 'failed'
				? {
						text: t('common:sendScreen.badgeFailed', { count: count('error') }),
						tone: 'error',
					}
				: stage === 'sent'
					? { text: t('common:sendScreen.badgeSent'), tone: 'success' }
					: stage === 'link'
						? {
								text: linkDone
									? t('common:sendScreen.badgeSent')
									: t('common:sendScreen.badgeLink'),
								tone: linkDone ? 'success' : 'muted',
							}
						: null

	// The Send button names who it goes to, so the outcome is clear before pressing.
	const everyone = [...myDevices, ...contacts, ...nearby]
	const firstName = everyone.find((r) => r.id === selected[0])?.name ?? ''
	const sendLabel = progressing
		? selected.length === 1
			? t('common:sendScreen.alsoSendToName', { name: firstName })
			: t('common:sendScreen.alsoSendToCount', { count: selected.length })
		: selected.length === 1
			? t('common:sendScreen.sendToName', { name: firstName })
			: t('common:sendScreen.sendToCount', { count: selected.length })

	// One primary action per state (plus at most one secondary).
	const action =
		selected.length > 0 && stage !== 'link' ? (
			selection ? (
				<Button size="lg" onClick={onSendSelected}>
					<TextMorph as="span">{sendLabel}</TextMorph>
				</Button>
			) : (
				<Button size="lg" onClick={onChooseFiles}>
					{t('common:sendScreen.chooseFilesToSend')}
				</Button>
			)
		) : stage === 'picked' ? (
			<Button size="lg" disabled>
				{t('common:sendScreen.chooseDevice')}
			</Button>
		) : stage === 'sending' || (stage === 'link' && !linkDone) ? (
			<Button size="lg" variant="secondary" onClick={onCancelSend}>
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
				<Button size="lg" onClick={onSendMore}>
					{t('common:sendScreen.sendMore')}
				</Button>
				<Button size="lg" variant="secondary" onClick={onDone}>
					{t('common:sendScreen.done')}
				</Button>
			</>
		) : undefined

	const main = (
		<div className="flex min-w-0 flex-col gap-6">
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
			{offline && (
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
				// The current transfer stays on Send: what is going, to whom, and how.
				<section className="flex flex-col gap-1">
					<SectionHeading
						action={
							selection && (
								<span className="text-muted-foreground text-xs">
									{selection.total}
								</span>
							)
						}
					>
						{stage === 'link'
							? t('common:sendScreen.linkTitle')
							: (selection?.title ?? t('common:sendScreen.sending'))}
					</SectionHeading>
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
					{(stage === 'sending' || (stage === 'link' && !linkDone)) && (
						<p className="pt-2 text-muted-foreground text-xs">
							{stage === 'link'
								? t('common:sendScreen.keepOpenLink')
								: t('common:sendScreen.keepsGoing')}
						</p>
					)}
				</section>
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
				</>
			)}

			{today}
		</div>
	)

	return (
		<>
			<ScreenShell
				title={t('common:sendScreen.title')}
				titleExtra={
					badge && (
						<span
							className={cn(
								'ml-1 shrink-0 rounded-full border px-2 py-0.5 font-medium text-xs',
								toneText[badge.tone]
							)}
						>
							{badge.text}
						</span>
					)
				}
				history={onHistory}
				action={action}
				wide
			>
				{/* Phones: one column. Wide windows: devices beside the files. */}
				<div className="flex flex-col gap-6 @4xl:grid @4xl:grid-cols-[minmax(0,1fr)_20rem] @4xl:items-start @4xl:gap-8">
					{main}
					<aside className="flex flex-col gap-4 @4xl:sticky @4xl:top-0">
						{stage !== 'link' && (
							<RecipientList
								myDevices={myDevices}
								contacts={contacts}
								nearby={nearby}
								selected={selected}
								onTap={onRecipientTap}
								onPair={onPairDevice}
								onSomeoneElse={onSomeoneElse}
							/>
						)}
					</aside>
				</div>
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
