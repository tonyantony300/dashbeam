import {
	CircleCheckFill,
	Link as LinkIcon,
	Plus,
	QrCode,
} from '@gravity-ui/icons'
import { Link } from 'react-router-dom'
import { Button } from '@/components/ds/button'
import { Icon } from '@/components/ds/icon'
import { ListRow } from '@/components/ds/list-row'
import { Tile } from '@/components/ds/tile'
import { useTranslation } from '@/i18n'
import { deviceGlyph } from '@/lib/device-glyph'
import { IS_PAIRING_CAPABLE } from '@/lib/platform'
import { cn } from '@/lib/utils'
import { type SendTarget, sameTarget, type TargetRow } from './use-send-targets'

export function targetStatusLabel(row: TargetRow, t: (k: string) => string) {
	if (row.status === 'nearby') return t('common:sendPage.nearbyNotPaired')
	return row.status === 'online'
		? t('common:shell.online')
		: t('common:shell.offline')
}

/** 320px "Send to" side panel: device list + share link card. */
export function SendToPanel({
	rows,
	selected,
	onSelect,
	locked,
	onCreateLink,
	canCreateLink,
	className,
}: {
	rows: TargetRow[]
	selected: SendTarget | null
	onSelect: (target: SendTarget | null) => void
	locked: boolean
	onCreateLink: () => void
	canCreateLink: boolean
	className?: string
}) {
	const { t } = useTranslation()
	return (
		<aside
			className={cn(
				'flex w-[320px] shrink-0 flex-col gap-5 overflow-y-auto border-line border-s bg-sidebar px-5 py-6',
				className
			)}
		>
			{IS_PAIRING_CAPABLE ? (
				<>
					<h2 className="text-heading text-foreground">
						{t('common:sendPage.sendTo')}
					</h2>
					<div className="-mx-2 -mt-2 flex flex-col gap-0.5">
						{rows.length === 0 ? (
							<p className="px-3 py-2 text-desc text-foreground-tertiary">
								{t('common:sendPage.noDevices')}
							</p>
						) : (
							rows.map((row) => {
								const isSelected = sameTarget(selected, row.target)
								return (
									<ListRow
										key={`${row.target.kind}:${row.target.endpointId}`}
										role="button"
										tabIndex={row.available && !locked ? 0 : -1}
										aria-pressed={isSelected}
										interactive={row.available && !locked}
										state={
											isSelected
												? 'selected'
												: row.available
													? 'default'
													: 'dim'
										}
										onClick={() => {
											if (!row.available || locked) return
											onSelect(isSelected ? null : row.target)
										}}
										onKeyDown={(event) => {
											if (event.key !== 'Enter' && event.key !== ' ') return
											event.preventDefault()
											if (!row.available || locked) return
											onSelect(isSelected ? null : row.target)
										}}
										lead={
											<Tile
												presence={
													row.status === 'offline' ? 'offline' : 'online'
												}
											>
												<Icon icon={deviceGlyph(row.deviceType)} />
											</Tile>
										}
										title={row.name}
										desc={targetStatusLabel(row, t)}
										trail={
											isSelected ? (
												<Icon
													icon={CircleCheckFill}
													className="text-foreground"
												/>
											) : null
										}
									/>
								)
							})
						)}
					</div>
					<Link
						to="/settings/devices"
						className="flex h-9 items-center justify-center gap-2 rounded-sm text-label text-foreground-secondary transition-colors hover:bg-surface hover:text-foreground"
					>
						<Icon icon={Plus} size="sm" />
						{t('common:sendPage.pairDevice')}
					</Link>
				</>
			) : null}
			<div className="mt-auto flex flex-col gap-3 rounded-lg border border-line bg-raised p-4">
				<div className="flex items-center gap-3">
					<Tile>
						<Icon icon={QrCode} />
					</Tile>
					<div className="flex min-w-0 flex-1 flex-col gap-0.5">
						<span className="text-label text-foreground">
							{t('common:sendPage.shareLink')}
						</span>
						<span className="text-desc text-foreground-secondary">
							{t('common:sendPage.shareLinkDesc')}
						</span>
					</div>
				</div>
				<Button
					tone="secondary"
					size="sm"
					width="full"
					disabled={!canCreateLink}
					onClick={onCreateLink}
					icon={<Icon icon={LinkIcon} size="sm" />}
				>
					{t('common:sendPage.createTicket')}
				</Button>
			</div>
		</aside>
	)
}
