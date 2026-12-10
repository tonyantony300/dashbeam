import { cn } from '@/lib/utils'

/** 2–3 mutually exclusive options on a surface track. */
export function Segmented<T extends string>({
	value,
	options,
	onChange,
	width = 'auto',
	disabled,
	label,
}: {
	value: T
	options: { value: T; label: string }[]
	onChange: (value: T) => void
	width?: 'auto' | 'full'
	disabled?: boolean
	label: string
}) {
	return (
		<fieldset
			aria-label={label}
			className={cn(
				'm-0 inline-flex h-9 min-w-0 items-center border-0 gap-0.5 rounded-sm bg-surface p-0.5',
				width === 'full' && 'flex w-full'
			)}
		>
			{options.map((option) => {
				const selected = option.value === value
				return (
					<button
						key={option.value}
						type="button"
						aria-pressed={selected}
						disabled={disabled}
						onClick={() => onChange(option.value)}
						className={cn(
							'h-full flex-1 cursor-pointer rounded-xs px-3 text-desc font-medium transition-colors duration-150 disabled:cursor-default disabled:opacity-50',
							selected
								? 'bg-raised text-foreground shadow-pill'
								: 'text-foreground-secondary hover:text-foreground'
						)}
					>
						{option.label}
					</button>
				)
			})}
		</fieldset>
	)
}
