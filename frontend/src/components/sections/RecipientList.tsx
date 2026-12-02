import { LinkIcon } from '@phosphor-icons/react'
import { useTranslation } from '@/i18n'
import { DeviceIcon } from './DeviceIcon'
import { ListGroup, ListRow } from './ListRow'
import { ActionTile, PairDeviceRow } from './PairDeviceRow'
import { SectionHeading } from './SectionHeading'

export interface RecipientItem {
	id: string
	name: string
	/** Backend device type: phone, laptop, desktop or tablet. */
	deviceType?: string
	online: boolean
	trusted: boolean
}

interface RecipientListProps {
	myDevices: RecipientItem[]
	contacts: RecipientItem[]
	nearby: RecipientItem[]
	/** Ticked recipient ids; every device row is a checkbox. */
	selected: string[]
	/** Ticks or unticks a row. */
	onTap: (id: string) => void
	onPair: () => void
	/** "Send with a link or QR", the last row. */
	onSomeoneElse: () => void
}

type Group = 'mine' | 'contact' | 'nearby'

/** One list of who to send to, grouped; tick devices, then Send. State is shown before ticking. */
export function RecipientList({
	myDevices,
	contacts,
	nearby,
	selected,
	onTap,
	onPair,
	onSomeoneElse,
}: RecipientListProps) {
	const { t } = useTranslation()

	// One fact per subtitle.
	const stateOf = (r: RecipientItem, group: Group) =>
		group === 'nearby'
			? t('common:sendScreen.nearbyStatus')
			: r.online
				? t('common:sendScreen.online')
				: t('common:sendScreen.willSendWhenBack')

	const paired = myDevices.length + contacts.length > 0
	const groups: [string, Group, RecipientItem[]][] = [
		[t('common:sendScreen.myDevices'), 'mine', myDevices],
		[
			myDevices.length
				? t('common:sendScreen.otherPaired')
				: t('common:receiveScreen.visibilityPaired'),
			'contact',
			contacts,
		],
		// Kept even when empty once something is paired, so "nobody nearby" is stated.
		[t('common:sendScreen.nearbyStatus'), 'nearby', nearby],
	]
	const shown = groups.filter(
		([, group, items]) => items.length > 0 || (group === 'nearby' && paired)
	)

	const row = (r: RecipientItem, group: Group) => {
		const state = stateOf(r, group)
		// Trust is words, not an icon, so it can't be mistaken for the tick.
		const status = r.trusted
			? `${state} · ${t('common:sendScreen.acceptsAutomaticallyShort')}`
			: state
		return (
			<ListRow
				key={r.id}
				icon={<DeviceIcon type={r.deviceType} online={r.online} />}
				title={r.name}
				subtitle={status}
				label={`${r.name}, ${status}`}
				check={selected.includes(r.id)}
				onClick={() => onTap(r.id)}
			/>
		)
	}

	return (
		<div className="flex flex-col gap-4">
			{shown.length === 0 && (
				<section className="flex flex-col gap-1">
					<SectionHeading>{t('common:sendScreen.sendTo')}</SectionHeading>
					<p className="text-muted-foreground text-sm">
						{t('common:sendScreen.emptyDevices')}
					</p>
				</section>
			)}
			{shown.map(([heading, group, items]) => (
				<section key={group} className="flex flex-col gap-1">
					<SectionHeading>{heading}</SectionHeading>
					{items.length ? (
						<ListGroup>{items.map((r) => row(r, group))}</ListGroup>
					) : (
						<p className="text-muted-foreground text-sm">
							{t('common:sendScreen.emptyNearby')}
						</p>
					)}
				</section>
			))}
			<ListGroup>
				<PairDeviceRow onClick={onPair} />
				<ListRow
					icon={<ActionTile icon={<LinkIcon />} />}
					title={t('common:sendScreen.someoneElse')}
					onClick={onSomeoneElse}
				/>
			</ListGroup>
		</div>
	)
}
