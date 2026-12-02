import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'
import { useTranslation } from '@/i18n'
import { SectionHeading } from './SectionHeading'

/** The engine's discoverability values, shown as "Who can see me". */
export type ReceiveVisibility = 'everyone' | 'paired-only' | 'off'

// Engine: 'everyone' publishes on the LAN and accepts unpaired senders; 'paired-only'
// keeps paired devices only (unpaired control is refused); 'off' also stops LAN
// publishing, but paired devices still reach us over their control connections.
const OPTIONS: {
	value: ReceiveVisibility
	labelKey: string
	hintKey: string
}[] = [
	{
		value: 'everyone',
		labelKey: 'common:receiveScreen.visibilityEveryone',
		hintKey: 'common:receiveScreen.visibilityEveryoneHint',
	},
	{
		value: 'paired-only',
		labelKey: 'common:receiveScreen.visibilityPaired',
		hintKey: 'common:receiveScreen.visibilityPairedHint',
	},
	{
		value: 'off',
		labelKey: 'common:receiveScreen.visibilityNobody',
		hintKey: 'common:receiveScreen.visibilityNobodyHint',
	},
]

export function VisibilityChoice({
	value,
	onChange,
	deviceName,
	disabled = false,
}: {
	value: ReceiveVisibility
	onChange: (value: ReceiveVisibility) => void
	/** This device's name, used in the explanation line. */
	deviceName: string
	disabled?: boolean
}) {
	const { t } = useTranslation()
	return (
		<div className="flex flex-col gap-1">
			<SectionHeading id="visibility-choice-label">
				{t('common:receiveScreen.visibilityTitle')}
			</SectionHeading>
			<ToggleGroup
				aria-labelledby="visibility-choice-label"
				className="w-full gap-1 rounded-full bg-muted p-1"
				value={[value]}
				disabled={disabled}
				// Single selection that cannot be cleared: tapping the chosen option does nothing.
				onValueChange={(next) => {
					if (next[0]) onChange(next[0] as ReceiveVisibility)
				}}
			>
				{OPTIONS.map((option) => (
					<ToggleGroupItem
						key={option.value}
						value={option.value}
						className="h-8 flex-1 rounded-full border-0 px-1.5 text-muted-foreground text-sm before:rounded-full hover:bg-background/60 data-pressed:bg-background data-pressed:text-foreground data-pressed:shadow-xs"
					>
						{t(option.labelKey)}
					</ToggleGroupItem>
				))}
			</ToggleGroup>
			<p aria-live="polite" className="text-muted-foreground text-xs">
				{t((OPTIONS.find((o) => o.value === value) ?? OPTIONS[0]).hintKey, {
					name: deviceName,
				})}
			</p>
		</div>
	)
}
