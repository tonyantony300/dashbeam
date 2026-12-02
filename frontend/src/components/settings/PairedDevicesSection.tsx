import { CheckCircleIcon } from '@phosphor-icons/react'
import { type ChangeEvent, useState } from 'react'
import { AddContactSheet } from '@/components/sections/AddContactSheet'
import { DeviceIcon } from '@/components/sections/DeviceIcon'
import { ListGroup, ListRow, type RowTone } from '@/components/sections/ListRow'
import { PairDeviceRow } from '@/components/sections/PairDeviceRow'
import { SectionHeading } from '@/components/sections/SectionHeading'
import { SettingsList } from '@/components/sections/SettingsList'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { toastManager } from '@/components/ui/toast'
import { usePairing } from '@/hooks/usePairing'
import { useTranslation } from '@/i18n'
import {
	contactName,
	formatDeviceTypeLabel,
	isMyDevice,
	type PairedDevice,
	setPairedRelationship,
	sortPairedDevicesForList,
} from '@/lib/pairing-api'

type T = ReturnType<typeof useTranslation>['t']

const rtf = new Intl.RelativeTimeFormat(undefined, { numeric: 'auto' })
/** "Online" or "Seen 2 hours ago"; last_seen_at may be seconds or ms. */
function presenceLabel(d: PairedDevice, t: T): string {
	if (d.online) return t('common:contacts.online')
	if (!d.last_seen_at) return t('common:contacts.offline')
	const ms = d.last_seen_at < 1e12 ? d.last_seen_at * 1000 : d.last_seen_at
	const mins = Math.round((ms - Date.now()) / 60_000)
	const [v, u]: [number, Intl.RelativeTimeFormatUnit] =
		Math.abs(mins) < 60
			? [mins, 'minute']
			: Math.abs(mins) < 1440
				? [Math.round(mins / 60), 'hour']
				: [Math.round(mins / 1440), 'day']
	return t('common:contacts.seen', { when: rtf.format(v, u) })
}

/** Settings > Paired devices: my devices and contacts, with rename, trust, relationship and forget. */
export function PairedDevicesSection() {
	const { t } = useTranslation()
	const pairing = usePairing()
	const [openId, setOpenId] = useState<string | null>(null)
	const [adding, setAdding] = useState(false)

	const sorted = sortPairedDevicesForList(pairing.devices)
	const mine = sorted.filter(isMyDevice)
	const people = sorted.filter((d) => !isMyDevice(d))
	const open = pairing.devices.find((d) => d.endpoint_id === openId)

	const group = (label: string, devices: PairedDevice[], isMine: boolean) => (
		<section className="flex flex-col gap-1">
			<SectionHeading level="sub">{label}</SectionHeading>
			<ListGroup>
				{devices.map((d) => {
					const tone: RowTone = d.online && !isMine ? 'success' : 'muted'
					const status = d.online
						? t('common:sendScreen.online')
						: t('common:sendScreen.willSendWhenBack')
					const auto = t('common:sendScreen.acceptsAutomatically')
					return (
						<ListRow
							key={d.endpoint_id}
							icon={<DeviceIcon type={d.device_type} online={d.online} />}
							title={contactName(d)}
							subtitle={status}
							label={
								d.trusted ? `${contactName(d)}, ${status}, ${auto}` : undefined
							}
							meta={
								d.trusted ? (
									<span role="img" aria-label={auto} title={auto}>
										<CheckCircleIcon
											aria-hidden="true"
											className="size-4 shrink-0 text-muted-foreground"
										/>
									</span>
								) : undefined
							}
							tone={tone}
							onClick={() => setOpenId(d.endpoint_id)}
						/>
					)
				})}
			</ListGroup>
		</section>
	)

	const sheet = (
		<AddContactSheet open={adding} onOpenChange={setAdding} pairing={pairing} />
	)

	const addRow = (
		<ListGroup>
			<PairDeviceRow onClick={() => setAdding(true)} />
		</ListGroup>
	)

	if (open) {
		return (
			<>
				<PairedDeviceDetail
					device={open}
					onBack={() => setOpenId(null)}
					onForgotten={() => setOpenId(null)}
				/>
				{sheet}
			</>
		)
	}

	if (pairing.hasHydrated && pairing.devices.length === 0)
		return (
			<section className="flex flex-col gap-3">
				<p className="text-muted-foreground text-sm">
					{t('common:contacts.emptyBody')}
				</p>
				{addRow}
				{sheet}
			</section>
		)

	return (
		<section className="flex flex-col gap-3">
			{mine.length > 0 && group(t('common:contacts.myDevices'), mine, true)}
			{group(t('common:sendScreen.otherPaired'), people, false)}
			{addRow}
			{sheet}
		</section>
	)
}

/** One paired device: name on this device, accept-without-asking, relationship, forget. */
function PairedDeviceDetail({
	device,
	onBack,
	onForgotten,
}: {
	device: PairedDevice
	onBack: () => void
	onForgotten: () => void
}) {
	const { t } = useTranslation()
	const pairing = usePairing()
	const isMine = isMyDevice(device)
	const name_ = contactName(device)
	const [editing, setEditing] = useState(false)
	const [name, setName] = useState(device.display_name)
	const [removing, setRemoving] = useState(false)
	const fail = () =>
		toastManager.add({ title: t('common:contacts.failed'), type: 'error' })

	const saveName = async () => {
		setEditing(false)
		if (!name.trim() || name === device.display_name) return
		// The engine's local rename is the "name on this device".
		await pairing.renameDevice(device.endpoint_id, name.trim()).catch(fail)
	}

	const setMine = (mine: boolean) =>
		void setPairedRelationship(device.endpoint_id, mine ? 'mine' : 'contact')
			.then(() => pairing.refreshDevices())
			.catch(fail)

	const remove = async () => {
		setRemoving(true)
		try {
			await pairing.forget(device.endpoint_id)
			onForgotten()
		} catch {
			fail()
			setRemoving(false)
		}
	}

	return (
		<section className="flex flex-col gap-4">
			<Button variant="ghost" size="sm" className="self-start" onClick={onBack}>
				{t('common:settingsScreen.back')}
			</Button>
			<div className="flex flex-col items-center gap-1 py-2">
				<DeviceIcon
					type={device.device_type}
					online={device.online}
					size="lg"
				/>
				<div className="font-semibold text-lg">{name_}</div>
				<div className="text-muted-foreground text-xs">
					{formatDeviceTypeLabel(device.device_type)} ·{' '}
					{presenceLabel(device, t)}
					{device.added_via === 'link' &&
						` · ${t('common:contacts.addedByLink')}`}
				</div>
				{device.pairing_status === 'unpaired-remotely' && (
					<div className="text-center text-muted-foreground text-xs">
						{t('common:contacts.notAccepting', { name: name_ })}
					</div>
				)}
			</div>
			{editing && (
				<form
					className="flex gap-2"
					onSubmit={(e) => {
						e.preventDefault()
						void saveName()
					}}
				>
					<Input
						autoFocus
						value={name}
						onChange={(e: ChangeEvent<HTMLInputElement>) =>
							setName(e.target.value)
						}
						aria-label={t('common:contacts.nameOnDevice')}
					/>
					<Button type="submit">{t('common:contacts.save')}</Button>
				</form>
			)}
			<SettingsList
				rows={[
					{
						kind: 'value',
						label: t('common:contacts.nameOnDevice'),
						value: device.display_name,
						onClick: () => {
							setName(device.display_name)
							setEditing(true)
						},
					},
					{
						kind: 'toggle',
						label: t('common:contacts.acceptWithoutAsking'),
						on: device.trusted,
						onChange: (on) =>
							void pairing.trustDevice(device.endpoint_id, on).catch(fail),
					},
					{
						kind: 'toggle',
						label: t('common:contacts.isMyDevice'),
						description: t('common:contacts.isMyDeviceHint'),
						on: isMine,
						onChange: setMine,
					},
				]}
			/>
			<Button
				variant="ghost"
				className="self-center text-destructive"
				disabled={removing}
				onClick={() => void remove()}
			>
				{t('common:contacts.remove')}
			</Button>
		</section>
	)
}
