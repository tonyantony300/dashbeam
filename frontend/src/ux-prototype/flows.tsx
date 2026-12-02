/**
 * Dev-only gallery of the DashBeam screens: each state rendered with sample data.
 * Every callback is a no-op; nothing here talks to a backend.
 */
import { type ReactNode, useEffect, useRef, useState } from 'react'
import { ScreenShell } from '@/components/layouts/ScreenShell'
import {
	ReceiveView,
	type ReceiveViewProps,
} from '@/components/screens/ReceiveView'
import { SendView, type SendViewProps } from '@/components/screens/SendView'
import { AddContactSheet } from '@/components/sections/AddContactSheet'
import type { DeviceRef } from '@/components/sections/DeviceIcon'
import { DropTarget } from '@/components/sections/DropTarget'
import {
	type HistoryEntry,
	HistoryEmpty,
	HistoryList,
} from '@/components/sections/HistoryList'
import { IncomingRequestView } from '@/components/sections/IncomingRequestSheet'
import type { RecipientItem } from '@/components/sections/RecipientList'
import type { Recipient } from '@/components/sections/RecipientProgress'
import type { Item } from '@/components/sections/SelectionCard'
import { WaitingSends } from '@/components/sections/WaitingSends'
import type { ReceiveVisibility } from '@/components/sections/VisibilityChoice'
import type { usePairing } from '@/hooks/usePairing'
import { useTranslation } from '@/i18n'
import type { DeviceInfo, PairedDevice } from '@/lib/pairing-api'
import type { UnfinishedSend } from '@/lib/resumable-selection'
import { SettingsPage2 } from '@/routes/settings-v2'
import { usePairingDataStore } from '@/store/pairing-data-store'

export interface State {
	id: string
	label: string
	screen: ReactNode
	/** Drawers and sheets portal to the page, so they are shown once, in one frame. */
	overlay?: boolean
}

export interface Flow {
	id: string
	title: string
	states: State[]
}

const DL = String.raw`C:\Users\User\Downloads`
const noop = () => undefined
const NOW = Date.now()

// ---------- sample data ----------

const sara: DeviceRef = { name: "Sara's iPhone", type: 'phone', online: true }
const pixel: DeviceRef = { name: 'Pixel 8', type: 'phone', online: true }

const myDevices: RecipientItem[] = [
	{
		id: 'pixel',
		name: 'Pixel 8',
		deviceType: 'phone',
		online: true,
		trusted: true,
	},
	{
		id: 'macbook',
		name: 'MacBook Air',
		deviceType: 'laptop',
		online: false,
		trusted: true,
	},
]
const contacts: RecipientItem[] = [
	{
		id: 'sara-iphone',
		name: "Sara's iPhone",
		deviceType: 'phone',
		online: true,
		trusted: false,
	},
	{
		id: 'sara-laptop',
		name: "Sara's Laptop",
		deviceType: 'laptop',
		online: false,
		trusted: false,
	},
]
const nearby: RecipientItem[] = [
	{
		id: 'omar',
		name: "Omar's Galaxy",
		deviceType: 'phone',
		online: true,
		trusted: false,
	},
]

const items: Item[] = [
	{ name: 'Holiday 2026', kind: 'folder', size: '1.2 GB', detail: '214 items' },
	{ name: 'IMG_2041.HEIC', kind: 'image', size: '3.1 MB' },
	{ name: 'kids-beach.mov', kind: 'video', size: '412 MB' },
	{ name: 'tickets.pdf', kind: 'file', size: '220 KB' },
]
const picked = { title: '4 items', total: '1.6 GB', items }

// ---------- Send ----------

const sendBase: SendViewProps = {
	stage: 'idle',
	onHistory: noop,
	selection: null,
	onChooseFiles: noop,
	onChooseFolder: noop,
	myDevices,
	contacts,
	nearby,
	selected: [],
	onRecipientTap: noop,
	onSendSelected: noop,
	onPairDevice: noop,
	onSomeoneElse: noop,
	offline: null,
	onCancelOffline: noop,
	progress: [],
	linkDone: false,
	onRetry: noop,
	onDone: noop,
	onSendMore: noop,
	onCancelSend: noop,
	notice: null,
	onCloseNotice: noop,
	unfinished: null,
	onResumeUnfinished: noop,
	firewallHint: false,
	onDismissFirewallHint: noop,
	onFirewallHelp: noop,
	linkOpen: false,
	onLinkOpenChange: noop,
	linkUrl: null,
	onStopLink: noop,
	onCopyLink: noop,
}

const sendView = (over: Partial<SendViewProps> = {}) => (
	<SendView {...sendBase} {...over} />
)

/** Today's transfers, as Send lists them under the current one (declared below, read lazily). */
const today = () => <HistoryList groups={historyGroups.slice(0, 1)} />

/** Only what AddContactSheet reads; its host window is shown as already open. */
const pairingStub = {
	devices: [],
	pairingCode: 'dash-beam-4821-orbit',
	pairingTicket: null,
	hostExpiresIn: 540,
	isJoining: false,
	openHostPairing: () => Promise.resolve(),
	trustDevice: () => Promise.resolve(),
	refreshDevices: () => Promise.resolve(),
	join: () => Promise.resolve(),
} as unknown as ReturnType<typeof usePairing>

const queuedSend: UnfinishedSend = {
	id: 'queued-kids-beach',
	paths: ['/Movies/kids-beach.mov'],
	endpointId: 'sara-laptop',
	deviceName: "Sara's Laptop",
	status: 'queued',
	at: NOW,
}

const sendingRows: Recipient[] = [
	{ device: pixel, value: 72, status: 'Local network · 38 MB/s' },
	{
		device: sara,
		value: 31,
		status: 'Relay · 2.1 MB/s',
		hint: 'Going through a relay, which is slower. Same Wi-Fi usually connects directly.',
	},
]

// ---------- Receive ----------

const omarOffer: PendingOffer = {
	name: "Omar's Galaxy",
	type: 'phone',
	what: '3 files',
	onView: noop,
}

const receiveMe: DeviceRef = { name: "Ayoub's PC", type: 'desktop' }
const closedAlert = { open: false, title: '', description: '', onClose: noop }
const receiveBase = {
	showIosNotice: false,
	onOpenHistory: noop,
	alert: closedAlert,
}

type PendingOffer = Extract<ReceiveViewProps, { phase: 'idle' }>['pendingOffer']

const receiveIdle = (
	value: ReceiveVisibility,
	showIosNotice = false,
	pendingOffer: PendingOffer = null
) => (
	<ReceiveView
		{...receiveBase}
		showIosNotice={showIosNotice}
		phase="idle"
		me={receiveMe}
		visibility={{ value, onChange: noop }}
		pendingOffer={pendingOffer}
		ticket=""
		onTicketChange={noop}
		onReceive={noop}
		savePath={DL}
		onBrowseFolder={() => Promise.resolve()}
	/>
)

// ---------- Settings (real page, seeded pairing store) ----------

type PairingSeed = { devices: PairedDevice[]; thisDevice: DeviceInfo | null }

/** The seed in use; restored if a mounted section clears the store. */
let activeSeed: PairingSeed | null = null

function seedPairing(seed: PairingSeed) {
	activeSeed = seed
	usePairingDataStore.setState({ ...seed, hasHydrated: true })
}

// Outside Tauri, usePairing() clears the pairing store on mount; put the sample back.
usePairingDataStore.subscribe((state) => {
	if (!activeSeed) return
	if (
		state.devices !== activeSeed.devices ||
		state.thisDevice !== activeSeed.thisDevice
	) {
		usePairingDataStore.setState({ ...activeSeed })
	}
})

const device = (
	over: Pick<PairedDevice, 'endpoint_id' | 'display_name'> &
		Partial<PairedDevice>
): PairedDevice => ({
	device_type: 'phone',
	os: 'android',
	paired_at: NOW,
	last_seen_at: NOW,
	pairing_status: 'active',
	online: false,
	trusted: false,
	relationship: 'contact',
	added_via: 'in_person',
	...over,
})

const settingsSeed: PairingSeed = {
	thisDevice: {
		endpoint_id: 'ayoub-pc',
		display_name: "Ayoub's PC",
		device_type: 'desktop',
		os: 'windows',
	},
	devices: [
		device({
			endpoint_id: 'pixel8',
			display_name: 'Pixel 8',
			relationship: 'mine',
			online: true,
			trusted: true,
		}),
		device({
			endpoint_id: 'sara-iphone',
			display_name: "Sara's iPhone",
			os: 'ios',
			online: true,
		}),
		device({
			endpoint_id: 'sara-laptop',
			display_name: "Sara's Laptop",
			device_type: 'laptop',
			os: 'windows',
		}),
	],
}

function SettingsSample({ advancedOpen }: { advancedOpen: boolean }) {
	const root = useRef<HTMLDivElement>(null)
	const { t } = useTranslation()
	useState(() => seedPairing(settingsSeed))
	useEffect(() => {
		if (!advancedOpen) return
		const label = t('common:settingsScreen.advanced')
		const trigger = [...(root.current?.querySelectorAll('button') ?? [])].find(
			(b) => b.textContent?.trim() === label
		)
		if (trigger?.getAttribute('aria-expanded') !== 'true') trigger?.click()
	}, [advancedOpen, t])
	return (
		<div ref={root} className="h-full">
			<SettingsPage2 />
		</div>
	)
}

// ---------- History (page structure, sample entries) ----------

const historyGroups: { day: string; entries: HistoryEntry[] }[] = [
	{
		day: 'Today',
		entries: [
			{
				id: 'h1',
				direction: 'out',
				title: 'kids-beach.mov',
				who: sara,
				when: '9:41',
				status: 'Completed',
				tone: 'success',
			},
			{
				id: 'h2',
				direction: 'out',
				title: 'Holiday 2026 + 3',
				who: { name: "Sara's Laptop", type: 'laptop' },
				when: '7:58',
				status: 'Failed · tap to resume',
				tone: 'error',
				onClick: noop,
			},
		],
	},
	{
		day: 'Yesterday',
		entries: [
			{
				id: 'h3',
				direction: 'in',
				title: 'Holiday 2026 + 3',
				who: { name: "Omar's Galaxy", type: 'phone' },
				when: '18:12',
				status: 'Completed',
				tone: 'success',
			},
			{
				id: 'h4',
				direction: 'in',
				title: 'tickets.pdf',
				who: { name: "Mum's iPad", type: 'tablet' },
				when: '10:03',
				status: 'Stopped',
				tone: 'muted',
			},
		],
	},
]

function HistorySample({ empty }: { empty?: boolean }) {
	const { t } = useTranslation()
	return (
		<ScreenShell title={t('common:history.title')} back nav="send">
			{empty ? <HistoryEmpty /> : <HistoryList groups={historyGroups} />}
		</ScreenShell>
	)
}

// ---------- Flows ----------

export const flows: Flow[] = [
	{
		id: 'send',
		title: 'Send',
		states: [
			{ id: 'idle', label: 'Idle: nothing picked', screen: sendView() },
			{
				id: 'empty',
				label: 'Idle: no devices at all (empty state)',
				screen: sendView({ myDevices: [], contacts: [], nearby: [] }),
			},
			{
				id: 'nobody-nearby',
				label: 'Idle: paired devices, nobody nearby',
				screen: sendView({ nearby: [] }),
			},
			{
				id: 'pair',
				label: '"Pair a device" sheet',
				overlay: true,
				screen: (
					<>
						{sendView()}
						<AddContactSheet open onOpenChange={noop} pairing={pairingStub} />
					</>
				),
			},
			{
				id: 'picked',
				label: 'Picked: 4 items, 1.6 GB',
				screen: sendView({ stage: 'picked', selection: picked }),
			},
			{
				id: 'ticked',
				label: "Picked: Sara's iPhone ticked, Send to Sara's iPhone",
				screen: sendView({
					stage: 'picked',
					selection: picked,
					selected: ['sara-iphone'],
				}),
			},
			{
				id: 'select',
				label: 'Picked: 2 ticked, Send to 2',
				screen: sendView({
					stage: 'picked',
					selection: picked,
					selected: ['pixel', 'sara-iphone'],
				}),
			},
			{
				id: 'ticked-no-files',
				label: 'Nothing picked, a device ticked: Choose files to send',
				screen: sendView({ selected: ['pixel'] }),
			},
			{
				id: 'offline',
				label: "Offline: Sara's Laptop, queued",
				screen: sendView({
					stage: 'picked',
					selection: picked,
					offline: { id: 'sara-laptop', name: "Sara's Laptop" },
					waiting: (
						<WaitingSends
							sends={[queuedSend]}
							devices={[]}
							now={NOW}
							onConfirm={noop}
							onRemove={noop}
						/>
					),
				}),
			},
			{
				id: 'sending',
				label: 'Sending to 2: 72% local, 31% relay',
				screen: sendView({
					stage: 'sending',
					selection: picked,
					progress: sendingRows,
					today: today(),
				}),
			},
			{
				id: 'sending-add',
				label: 'Sending, another device ticked: Also send to',
				screen: sendView({
					stage: 'sending',
					selection: picked,
					progress: sendingRows,
					selected: ['sara-laptop'],
				}),
			},
			{
				id: 'sent',
				label: 'Sent',
				screen: sendView({
					stage: 'sent',
					selection: picked,
					today: today(),
					progress: [
						{
							device: pixel,
							value: 100,
							status: 'Delivered',
							tone: 'success',
						},
						{ device: sara, value: 100, status: 'Delivered', tone: 'success' },
					],
				}),
			},
			{
				id: 'failed',
				label: 'Failed: Retry',
				screen: sendView({
					stage: 'failed',
					selection: picked,
					progress: [
						{
							device: pixel,
							value: 100,
							status: 'Delivered',
							tone: 'success',
						},
						{
							device: sara,
							value: 46,
							status: 'Connection lost',
							hint: 'Keep both devices awake, then retry.',
							tone: 'error',
						},
					],
				}),
			},
			{
				id: 'link-active',
				label: 'Link share active: keep DashBeam open note',
				screen: sendView({
					stage: 'link',
					progress: [
						{
							device: { name: 'Link or QR' },
							value: 0,
							status: 'Waiting for someone to open it',
						},
					],
				}),
			},
			{
				id: 'failed-hidden',
				label: 'Failed: could not reach, may be hidden hint',
				screen: sendView({
					stage: 'failed',
					progress: [
						{
							device: { name: "Omar's Galaxy", type: 'phone' },
							value: 0,
							status: "Couldn't reach",
							hint: "Omar's Galaxy may be hidden. Ask them to set Who can see me to Everyone nearby.",
							tone: 'error',
						},
					],
				}),
			},
			{
				id: 'link',
				label: 'Link share open',
				overlay: true,
				screen: sendView({
					linkOpen: true,
					linkUrl: 'https://dashbeam.example/r/k7f2-9qxa-hold',
				}),
			},
			{
				id: 'unfinished',
				label: 'Unfinished transfer notice',
				screen: sendView({ unfinished: { name: 'Holiday 2026' } }),
			},
			{
				id: 'firewall',
				label: 'Firewall hint',
				screen: sendView({
					stage: 'sending',
					progress: [
						{ device: sara, value: 0, status: 'Waiting for Sara to accept' },
					],
					firewallHint: true,
				}),
			},
		],
	},
	{
		id: 'receive',
		title: 'Receive',
		states: [
			{
				id: 'idle',
				label: 'Idle: visibility everyone',
				screen: receiveIdle('everyone'),
			},
			{
				id: 'paired',
				label: 'Idle: visibility paired only',
				screen: receiveIdle('paired-only'),
			},
			{
				id: 'nobody',
				label: 'Idle: visibility no one (explanation line)',
				screen: receiveIdle('off'),
			},
			{
				id: 'offer',
				label: 'Idle: an offer is waiting',
				screen: receiveIdle('everyone', false, omarOffer),
			},
			{
				id: 'badge',
				label: 'Nav badge on Receive: 1 waiting',
				screen: (
					<ScreenShell title="Send" nav="send" badge={{ receive: 1 }}>
						<DropTarget onFiles={noop} onFolder={noop} />
					</ScreenShell>
				),
			},
			{
				id: 'incoming',
				label: 'Incoming offer sheet',
				overlay: true,
				screen: (
					<>
						{receiveIdle('everyone')}
						<IncomingRequestView
							open
							onOpenChange={noop}
							senderName="Omar's Galaxy"
							senderType="phone"
							offer={{
								fileCount: 3,
								totalSize: 96 * 1024 * 1024,
								savePath: 'Downloads',
							}}
							onDecline={noop}
							onAccept={noop}
						/>
					</>
				),
			},
			{
				id: 'receiving',
				label: 'Receiving 45%',
				screen: (
					<ReceiveView
						{...receiveBase}
						phase="receiving"
						percentage={45}
						status="kids-beach.mov · 12.4 MB/s · ~18 s"
						onCancel={noop}
					/>
				),
			},
			{
				id: 'completed',
				label: 'Completed',
				screen: (
					<ReceiveView
						{...receiveBase}
						phase="completed"
						stopped={false}
						fileName="kids-beach.mov"
						fileSize={412 * 1024 * 1024}
						from="Omar's Galaxy"
						downloadPath={DL}
						canShowInFolder
						exportPending={false}
						onDone={noop}
						onShowInFolder={noop}
					/>
				),
			},
			{
				id: 'stopped',
				label: 'Stopped',
				screen: (
					<ReceiveView
						{...receiveBase}
						phase="completed"
						stopped
						fileName="kids-beach.mov"
						fileSize={96 * 1024 * 1024}
						canShowInFolder={false}
						exportPending={false}
						onDone={noop}
						onShowInFolder={noop}
					/>
				),
			},
			{
				id: 'ios',
				label: 'iOS notice',
				screen: receiveIdle('everyone', true),
			},
		],
	},
	{
		id: 'settings',
		title: 'Settings',
		states: [
			{
				id: 'collapsed',
				label: 'Settings: Advanced collapsed',
				screen: <SettingsSample advancedOpen={false} />,
			},
			{
				id: 'advanced',
				label: 'Settings: Advanced expanded',
				screen: <SettingsSample advancedOpen />,
			},
		],
	},
	{
		id: 'history',
		title: 'History',
		states: [
			{
				id: 'empty',
				label: 'Empty: nothing sent or received yet',
				screen: <HistorySample empty />,
			},
			{
				id: 'list',
				label: 'Sends and receives, one failed send that can resume',
				screen: <HistorySample />,
			},
		],
	},
]
