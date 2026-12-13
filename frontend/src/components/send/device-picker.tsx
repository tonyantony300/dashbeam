import { ChevronDown, Magnifier, Plus } from '@gravity-ui/icons'
import { useMemo } from 'react'
import { CheckMark } from '@/components/ds/checkbox'
import { Icon } from '@/components/ds/icon'
import { ListRow } from '@/components/ds/list-row'
import { Tile } from '@/components/ds/tile'
import {
	Menu,
	MenuPopup,
	MenuRadioGroup,
	MenuRadioItem,
	MenuTrigger,
} from '@/components/ui/menu'
import { Tooltip, TooltipPopup, TooltipTrigger } from '@/components/ui/tooltip'
import { useTranslation } from '@/i18n'
import { deviceGlyph } from '@/lib/device-glyph'
import { cn } from '@/lib/utils'
import { formatLastSent } from './use-last-sent'
import {
	type SendTarget,
	sameTarget,
	type TargetRow,
	type TargetSort,
} from './use-send-targets'

type T = (key: string, options?: Record<string, unknown>) => string

export function targetKey(target: SendTarget) {
	return `${target.kind}:${target.endpointId}`
}

/** "Online · last sent 15:02", "Offline · last sent Monday", "Nearby · not paired". */
export function targetDesc(row: TargetRow, t: T) {
	if (row.status === 'nearby') return t('common:sendPage.nearbyNotPaired')
	const presence =
		row.status === 'online'
			? t('common:shell.online')
			: t('common:shell.offline')
	const sent = row.lastSentAt
		? t('common:sendPage.lastSent', { time: formatLastSent(row.lastSentAt) })
		: t('common:sendPage.neverSent')
	return `${presence} · ${sent}`
}

/** Search field + "Pair a device" icon button (desktop side panel). */
export function DeviceSearch({
	value,
	onChange,
	onPair,
}: {
	value: string
	onChange: (value: string) => void
	onPair?: () => void
}) {
	const { t } = useTranslation()
	const label = t('common:sendPage.pairDevice')
	return (
		<div className="flex shrink-0 items-center gap-2">
			<label className="flex h-10 min-w-0 flex-1 items-center gap-2 rounded-md border border-line bg-raised px-3 text-foreground-tertiary transition-colors focus-within:border-foreground-tertiary">
				<Icon icon={Magnifier} size="sm" />
				<input
					type="search"
					value={value}
					onChange={(event) => onChange(event.target.value)}
					placeholder={t('common:sendPage.searchDevices')}
					aria-label={t('common:sendPage.searchDevices')}
					className="min-w-0 flex-1 bg-transparent text-label text-foreground outline-none placeholder:text-foreground-tertiary [&::-webkit-search-cancel-button]:hidden"
				/>
			</label>
			{onPair ? (
				<Tooltip>
					<TooltipTrigger
						render={
							<button
								type="button"
								aria-label={label}
								onClick={onPair}
								className="inline-flex size-10 shrink-0 cursor-pointer items-center justify-center rounded-md border border-line bg-raised text-foreground outline-none transition-colors hover:bg-surface focus-visible:ring-2 focus-visible:ring-foreground-tertiary/40"
							/>
						}
					>
						<Icon icon={Plus} size="sm" />
					</TooltipTrigger>
					<TooltipPopup side="top">{label}</TooltipPopup>
				</Tooltip>
			) : null}
		</div>
	)
}

/**
 * The one "Devices" list (PR 377 + C): tick one or more, sorted by recently
 * used. Ticked rows stay in place; offline rows stay in place, dimmed.
 */
export function DeviceList({
	rows,
	picked,
	inShare,
	onToggle,
	sort,
	onSortChange,
	query = '',
	className,
}: {
	rows: TargetRow[]
	picked: SendTarget[]
	/** Devices the live share already went to: shown ticked, not pickable. */
	inShare: SendTarget[]
	onToggle: (target: SendTarget) => void
	sort: TargetSort
	onSortChange: (sort: TargetSort) => void
	query?: string
	className?: string
}) {
	const { t } = useTranslation()
	const shown = useMemo(() => {
		const q = query.trim().toLowerCase()
		return q ? rows.filter((row) => row.name.toLowerCase().includes(q)) : rows
	}, [rows, query])

	return (
		<div className={cn('flex flex-col', className)}>
			<div className="flex items-center justify-between gap-2 pt-4 pb-1">
				<span className="flex items-center gap-1.5 text-label font-semibold text-foreground">
					{t('common:sendPage.devices')}
					<span className="text-caption font-normal text-foreground-tertiary tabular-nums">
						{rows.length}
					</span>
				</span>
				<SortMenu sort={sort} onChange={onSortChange} />
			</div>
			<div className="-mx-3 flex flex-col">
				{rows.length === 0 ? (
					<p className="px-3 py-3 text-desc text-foreground-tertiary">
						{t('common:sendPage.noDevices')}
					</p>
				) : shown.length === 0 ? (
					<p className="px-3 py-3 text-desc text-foreground-tertiary">
						{t('common:sendPage.noMatch')}
					</p>
				) : (
					shown.map((row) => {
						const sent = inShare.some((x) => sameTarget(x, row.target))
						const checked =
							sent || picked.some((x) => sameTarget(x, row.target))
						const enabled = row.available && !sent
						const toggle = () => {
							if (enabled) onToggle(row.target)
						}
						return (
							<ListRow
								key={targetKey(row.target)}
								role="checkbox"
								aria-checked={checked}
								aria-disabled={!enabled}
								tabIndex={enabled ? 0 : -1}
								interactive={enabled}
								state={row.available ? 'default' : 'dim'}
								onClick={toggle}
								onKeyDown={(event) => {
									if (event.key !== 'Enter' && event.key !== ' ') return
									event.preventDefault()
									toggle()
								}}
								lead={
									<Tile
										presence={row.status === 'offline' ? 'offline' : 'online'}
									>
										<Icon icon={deviceGlyph(row.deviceType)} />
									</Tile>
								}
								title={row.name}
								desc={
									sent ? t('common:sendPage.inThisSend') : targetDesc(row, t)
								}
								trail={
									<CheckMark
										checked={checked}
										className={cn(!enabled && 'opacity-50')}
									/>
								}
							/>
						)
					})
				)}
			</div>
		</div>
	)
}

function SortMenu({
	sort,
	onChange,
}: {
	sort: TargetSort
	onChange: (sort: TargetSort) => void
}) {
	const { t } = useTranslation()
	return (
		<Menu>
			<MenuTrigger
				render={
					<button
						type="button"
						className="-me-1.5 inline-flex h-7 cursor-pointer items-center gap-1 rounded-xs px-1.5 text-caption font-medium text-foreground-secondary outline-none transition-colors hover:bg-surface hover:text-foreground focus-visible:ring-2 focus-visible:ring-foreground-tertiary/40"
					/>
				}
			>
				{sort === 'recent'
					? t('common:sendPage.recentlyUsed')
					: t('common:sendPage.byName')}
				<Icon icon={ChevronDown} size="xs" />
			</MenuTrigger>
			<MenuPopup align="end" side="bottom" sideOffset={4}>
				<MenuRadioGroup
					value={sort}
					onValueChange={(value) => onChange(value as TargetSort)}
				>
					<MenuRadioItem value="recent">
						{t('common:sendPage.recentlyUsed')}
					</MenuRadioItem>
					<MenuRadioItem value="name">
						{t('common:sendPage.byName')}
					</MenuRadioItem>
				</MenuRadioGroup>
			</MenuPopup>
		</Menu>
	)
}
