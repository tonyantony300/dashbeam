import { Switch } from '@/components/ui/switch'
import { ListGroup, ListRow } from './ListRow'
import { SectionHeading } from './SectionHeading'

export type Setting =
	| {
			kind: 'toggle'
			label: string
			description?: string
			on: boolean
			disabled?: boolean
			onChange?: (on: boolean) => void
	  }
	| {
			kind: 'value'
			label: string
			description?: string
			value: string
			onClick?: () => void
	  }

/** Grouped settings rows: toggles act immediately; values open a picker. */
export function SettingsList({
	label,
	rows,
}: {
	label?: string
	rows: Setting[]
}) {
	return (
		<section className="flex flex-col gap-1">
			{label && <SectionHeading>{label}</SectionHeading>}
			<ListGroup>
				{rows.map((r) =>
					r.kind === 'toggle' ? (
						<ListRow
							key={r.label}
							title={r.label}
							subtitle={r.description}
							trailing={
								<Switch
									checked={r.onChange ? r.on : undefined}
									defaultChecked={r.onChange ? undefined : r.on}
									disabled={r.disabled}
									onCheckedChange={r.onChange}
									aria-label={r.label}
								/>
							}
						/>
					) : (
						<ListRow
							key={r.label}
							title={r.label}
							subtitle={r.description}
							meta={
								<span className="shrink-0 text-muted-foreground text-sm">
									{r.value}
								</span>
							}
							onClick={r.onClick}
						/>
					)
				)}
			</ListGroup>
		</section>
	)
}
