import { ScreenShell } from '@/components/layouts/ScreenShell'
import { ReceiveSaveLocationPicker } from '@/components/receiver/ReceiveSaveLocationPicker'
import { type DeviceRef, DeviceIcon } from '@/components/sections/DeviceIcon'
import { ListGroup, ListRow } from '@/components/sections/ListRow'
import { RecipientProgress } from '@/components/sections/RecipientProgress'
import { SectionHeading } from '@/components/sections/SectionHeading'
import { StatusNotice } from '@/components/sections/StatusNotice'
import {
	type ReceiveVisibility,
	VisibilityChoice,
} from '@/components/sections/VisibilityChoice'
import { Button } from '@/components/ui/button'
import {
	Drawer,
	DrawerDescription,
	DrawerFooter,
	DrawerHeader,
	DrawerPopup,
	DrawerTitle,
} from '@/components/ui/drawer'
import { Input } from '@/components/ui/input'
import { useTranslation } from '@/i18n'
import { formatFileSize } from '@/lib/utils'

type ReceiveAlert = {
	open: boolean
	title: string
	description: string
	onClose: () => void
}

type IdleProps = {
	phase: 'idle'
	/** This device: its name and type, shown as "Visible as ...". */
	me: DeviceRef
	/** Null hides the choice (not supported on this platform). */
	visibility: {
		value: ReceiveVisibility
		onChange: (value: ReceiveVisibility) => void
	} | null
	/** An offer that was dismissed without answering; null when none is pending. */
	pendingOffer: {
		name: string
		type?: string
		/** e.g. "3 files". */
		what: string
		onView: () => void
	} | null
	ticket: string
	onTicketChange: (value: string) => void
	onReceive: () => void
	savePath: string
	onBrowseFolder: () => Promise<void>
}

type ReceivingProps = {
	phase: 'receiving'
	/** 0-100. */
	percentage: number
	status: string
	onCancel: () => void
}

type CompletedProps = {
	phase: 'completed'
	stopped: boolean
	fileName: string
	fileSize: number
	/** Sender device name, when known. */
	from?: string | null
	downloadPath?: string | null
	/** Desktop only, and not after a stop. */
	canShowInFolder: boolean
	exportPending: boolean
	onDone: () => void
	onShowInFolder: () => void
}

export type ReceiveViewProps = (IdleProps | ReceivingProps | CompletedProps) & {
	/** Shows the iPhone "keep DashBeam open" notice. */
	showIosNotice: boolean
	/** Clock button: opens history. */
	onOpenHistory?: () => void
	/** Receive outcome drawer. */
	alert: ReceiveAlert
}

/** Receive screen: idle (ready to receive), receiving, completed or stopped. Plain props only. */
export function ReceiveView(props: ReceiveViewProps) {
	const { t } = useTranslation()
	const { alert, showIosNotice, onOpenHistory } = props
	// engine-gap: a ticket receive carries no sender identity, so the device is generic.
	const sender: DeviceRef = { name: t('common:receiveScreen.sender') }

	// Receive outcomes arrive through `alert`, including which files were
	// renamed after the user chose keep both. The choice itself is asked before
	// writing by ReceiveConflictSheet (mounted in ReceiverProvider).
	const notice = (
		<Drawer
			open={alert.open}
			onOpenChange={(open) => {
				if (!open) alert.onClose()
			}}
		>
			<DrawerPopup showBar>
				<DrawerHeader>
					<DrawerTitle>{alert.title}</DrawerTitle>
					<DrawerDescription className="whitespace-pre-line">
						{alert.description}
					</DrawerDescription>
				</DrawerHeader>
				<DrawerFooter className="*:rounded-full">
					<Button size="lg" onClick={alert.onClose}>
						{t('common:ok')}
					</Button>
				</DrawerFooter>
			</DrawerPopup>
		</Drawer>
	)

	if (props.phase === 'idle') {
		return (
			<ScreenShell
				title={t('common:receiveScreen.title')}
				nav="receive"
				history={onOpenHistory}
			>
				{showIosNotice && (
					<StatusNotice tone="info" title={t('common:receiveScreen.iosTitle')}>
						{t('common:receiveScreen.iosBody')}
					</StatusNotice>
				)}
				<div className="flex flex-col items-center gap-2 py-2">
					<DeviceIcon type={props.me.type} size="lg" />
					<p className="text-center font-semibold text-base">
						{t('common:receiveScreen.visibleAs', { name: props.me.name })}
					</p>
				</div>
				{props.pendingOffer && (
					<ListGroup>
						<ListRow
							icon={<DeviceIcon type={props.pendingOffer.type} />}
							title={t('common:receiveScreen.offerWaiting', {
								name: props.pendingOffer.name,
								what: props.pendingOffer.what,
							})}
							meta={
								<span className="font-medium text-primary text-sm">
									{t('common:receiveScreen.viewOffer')}
								</span>
							}
							onClick={props.pendingOffer.onView}
						/>
					</ListGroup>
				)}
				{props.visibility && (
					<VisibilityChoice
						value={props.visibility.value}
						onChange={props.visibility.onChange}
						deviceName={props.me.name}
					/>
				)}
				<div className="flex flex-col gap-1">
					<SectionHeading id="receive-ticket-label">
						{t('common:receiveScreen.haveCode')}
					</SectionHeading>
					<form
						className="flex gap-2"
						onSubmit={(e) => {
							e.preventDefault()
							if (props.ticket.trim()) props.onReceive()
						}}
					>
						<Input
							id="receive-ticket"
							aria-labelledby="receive-ticket-label"
							className="flex-1 rounded-full"
							value={props.ticket}
							onValueChange={props.onTicketChange}
							placeholder={t('common:receiveScreen.placeholder')}
						/>
						<Button
							type="submit"
							className="rounded-full"
							disabled={!props.ticket.trim()}
						>
							{t('common:receiveScreen.receive')}
						</Button>
					</form>
				</div>
				<ReceiveSaveLocationPicker
					savePath={props.savePath}
					onBrowseFolder={props.onBrowseFolder}
				/>
				{notice}
			</ScreenShell>
		)
	}

	if (props.phase === 'completed') {
		const showFolder = props.canShowInFolder
		return (
			<ScreenShell
				title={t(
					props.stopped
						? 'common:receiveScreen.stopped'
						: 'common:receiveScreen.received'
				)}
				nav="receive"
				history={onOpenHistory}
				action={
					<>
						{/* No open-file API exists yet (only reveal), so the primary is Show in folder. */}
						{showFolder && (
							<Button
								size="lg"
								disabled={props.exportPending}
								onClick={props.onShowInFolder}
							>
								{t('common:receiveScreen.showInFolder')}
							</Button>
						)}
						<Button
							size="lg"
							variant={showFolder ? 'secondary' : 'default'}
							onClick={props.onDone}
						>
							{t('common:receiveScreen.done')}
						</Button>
					</>
				}
			>
				<div className="flex flex-col items-center gap-2 py-2 text-center">
					<DeviceIcon type={sender.type} size="lg" />
					<p className="break-all font-semibold text-base">{props.fileName}</p>
					<p className="text-muted-foreground text-sm">
						{formatFileSize(props.fileSize)}
					</p>
					{props.from && (
						<p className="text-muted-foreground text-sm">
							{t('common:receiveScreen.receivedFrom', { name: props.from })}
						</p>
					)}
					{props.downloadPath && (
						<p className="break-all text-muted-foreground text-xs">
							{props.downloadPath}
						</p>
					)}
				</div>
				{notice}
			</ScreenShell>
		)
	}

	return (
		<ScreenShell
			title={t('common:receiveScreen.receiving')}
			nav="receive"
			history={onOpenHistory}
			action={
				<Button size="lg" variant="ghost" onClick={props.onCancel}>
					{t('common:cancel')}
				</Button>
			}
		>
			<RecipientProgress
				recipients={[
					{
						device: sender,
						value: props.percentage,
						status: props.status,
					},
				]}
			/>
			{notice}
		</ScreenShell>
	)
}
