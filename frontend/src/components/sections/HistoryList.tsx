import {
	ArrowDownLeftIcon,
	ArrowUpRightIcon,
	ClockCounterClockwiseIcon,
} from '@phosphor-icons/react'
import { useTranslation } from '@/i18n'
import { cn } from '@/lib/utils'
import { type DeviceRef, DeviceIcon } from './DeviceIcon'
import { ListGroup, ListRow, type RowTone, toneText } from './ListRow'
import { SectionHeading } from './SectionHeading'

export interface HistoryEntry {
	direction: 'in' | 'out'
	title: string
	who: DeviceRef
	when: string
	status: string
	tone?: RowTone
	/** Stable key; falls back to title + when. */
	id?: string
	onClick?: () => void
}

/** Recent transfers by day, led by the device it was with. */
export function HistoryList({
	groups,
}: {
	groups: { day: string; entries: HistoryEntry[] }[]
}) {
	const { t } = useTranslation()
	return (
		<div className="flex flex-col gap-6">
			{groups.map((g) => (
				<section key={g.day} className="flex flex-col gap-1">
					<SectionHeading>{g.day}</SectionHeading>
					<ListGroup>
						{g.entries.map((e) => {
							const Arrow =
								e.direction === 'in' ? ArrowDownLeftIcon : ArrowUpRightIcon
							return (
								<ListRow
									key={e.id ?? e.title + e.when}
									icon={<DeviceIcon type={e.who.type} />}
									title={e.title}
									subtitle={`${t(e.direction === 'in' ? 'common:history.from' : 'common:history.to', { name: e.who.name })} · ${e.when}`}
									onClick={e.onClick}
									meta={
										<span
											className={cn(
												'flex shrink-0 items-center gap-1 text-xs',
												toneText[e.tone ?? 'muted']
											)}
										>
											<Arrow weight="bold" className="size-3.5" />
											{e.status}
										</span>
									}
								/>
							)
						})}
					</ListGroup>
				</section>
			))}
		</div>
	)
}

/** Nothing sent or received yet. */
export function HistoryEmpty() {
	const { t } = useTranslation()
	return (
		<div className="flex flex-col items-center gap-1 py-16 text-center">
			<span
				aria-hidden="true"
				className="mb-3 grid size-14 place-items-center rounded-2xl bg-muted text-foreground"
			>
				<ClockCounterClockwiseIcon className="size-7" />
			</span>
			<p className="font-medium text-sm">{t('common:history.empty.title')}</p>
			<p className="text-muted-foreground text-xs">
				{t('common:history.empty.description')}
			</p>
		</div>
	)
}
