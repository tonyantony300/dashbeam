import { CheckCircleIcon, WarningCircleIcon } from '@phosphor-icons/react'
import { SlidingNumber } from '@/components/motion/sliding-number'
import { Progress } from '@/components/ui/progress'
import { type DeviceRef, DeviceIcon } from './DeviceIcon'
import { ListGroup, ListRow, type RowTone } from './ListRow'

export interface Recipient {
	device: DeviceRef
	/** 0–100 */
	value: number
	status: string
	/** Secondary line, e.g. why a transfer is slow and what to try. */
	hint?: string
	tone?: 'default' | 'warning' | 'error' | 'success'
}

const rowTone: Record<NonNullable<Recipient['tone']>, RowTone> = {
	default: 'muted',
	warning: 'warning',
	error: 'error',
	success: 'success',
}

/** Trailing state: a tick when done, an error mark when failed, else the rolling percent. */
function Result({ tone, value }: { tone: Recipient['tone']; value: number }) {
	if (tone === 'success')
		return (
			<CheckCircleIcon
				aria-hidden="true"
				weight="fill"
				className="size-5 shrink-0 text-success motion-safe:animate-in motion-safe:zoom-in-50"
			/>
		)
	if (tone === 'error')
		return (
			<WarningCircleIcon
				aria-hidden="true"
				weight="fill"
				className="size-5 shrink-0 text-destructive"
			/>
		)
	return (
		<span className="flex shrink-0 items-baseline font-semibold text-sm tabular-nums">
			<SlidingNumber value={value} />
			<span className="text-muted-foreground text-xs">%</span>
		</span>
	)
}

/** One row per recipient: device tile, what's happening, a bar, and a rolling percent. */
export function RecipientProgress({ recipients }: { recipients: Recipient[] }) {
	return (
		<ListGroup>
			{recipients.map((r) => (
				<ListRow
					key={r.device.name + r.device.type}
					icon={<DeviceIcon type={r.device.type} />}
					title={r.device.name}
					subtitle={r.status}
					tone={rowTone[r.tone ?? 'default']}
					meta={<Result tone={r.tone} value={r.value} />}
				>
					<Progress
						value={r.value}
						aria-label={`${r.device.name}: ${r.value}%`}
						className="mt-1.5"
					/>
					{r.hint && (
						<span className="mt-1 block text-muted-foreground text-xs">
							{r.hint}
						</span>
					)}
				</ListRow>
			))}
		</ListGroup>
	)
}
