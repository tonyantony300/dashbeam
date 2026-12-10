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
				'm-0 inline-flex min-w-0 items-center gap-0.5 rounded-md border-0 bg-surface p-[3px]',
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
							'inline-flex h-7 flex-1 cursor-pointer items-center justify-center rounded-[7px] px-3 text-desc font-medium transition-colors duration-150 disabled:cursor-default disabled:opacity-50',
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
