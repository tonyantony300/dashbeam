import { CheckCircleIcon, LinkIcon } from '@phosphor-icons/react'
import { Button } from '@/components/ui/button'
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
	/** Files are picked, so sending to several at once makes sense. */
	canSelect: boolean
	/** Multi-select mode: rows become checkboxes. */
	selecting: boolean
	onSelectingChange: (selecting: boolean) => void
	selected: string[]
	/** Tap in normal mode sends now; in multi-select it ticks the row. */
	onTap: (id: string) => void
	onPair: () => void
	/** "Send with a link or QR", the last row. */
	onSomeoneElse: () => void
}

type Group = 'mine' | 'contact' | 'nearby'

/** One list of who to send to, grouped; state is shown before tapping. */
export function RecipientList({
	myDevices,
	contacts,
	nearby,
	canSelect,
	selecting,
	onSelectingChange,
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
		const status = stateOf(r, group)
		const auto = t('common:sendScreen.acceptsAutomatically')
		return (
			<ListRow
				key={r.id}
				icon={<DeviceIcon type={r.deviceType} online={r.online} />}
				title={r.name}
				subtitle={status}
				label={
					r.trusted ? `${r.name}, ${status}, ${auto}` : `${r.name}, ${status}`
				}
				check={selecting ? selected.includes(r.id) : undefined}
				meta={
					r.trusted && !selecting ? (
						<span role="img" aria-label={auto} title={auto}>
							<CheckCircleIcon
								aria-hidden="true"
								className="size-4 shrink-0 text-muted-foreground"
							/>
						</span>
					) : undefined
				}
				onClick={() => onTap(r.id)}
			/>
		)
	}

	const selectToggle = canSelect ? (
		<Button
			size="xs"
			variant="ghost"
			aria-pressed={selecting}
			onClick={() => onSelectingChange(!selecting)}
		>
			{selecting
				? t('common:sendScreen.doneSelecting')
				: t('common:sendScreen.selectMultiple')}
		</Button>
	) : undefined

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
			{shown.map(([heading, group, items], i) => (
				<section key={group} className="flex flex-col gap-1">
					<SectionHeading action={i === 0 ? selectToggle : undefined}>
						{heading}
					</SectionHeading>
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
