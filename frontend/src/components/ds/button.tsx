import { cva, type VariantProps } from 'class-variance-authority'
import { type ButtonHTMLAttributes, forwardRef, type ReactNode } from 'react'
import { cn } from '@/lib/utils'

const buttonVariants = cva(
	'inline-flex shrink-0 cursor-pointer select-none items-center justify-center whitespace-nowrap border border-transparent font-medium leading-none outline-none transition-[transform,background-color,color,opacity] duration-150 focus-visible:ring-2 focus-visible:ring-foreground-tertiary/40 active:scale-[0.97] disabled:pointer-events-none disabled:opacity-50',
	{
		variants: {
			tone: {
				primary: 'bg-foreground text-primary-foreground hover:opacity-88',
				secondary: 'bg-surface text-foreground hover:bg-line',
				ghost:
					'bg-transparent text-foreground-secondary hover:bg-surface hover:text-foreground',
				danger: 'bg-danger-soft text-danger hover:opacity-88',
			},
			size: {
				md: 'h-9 gap-2 rounded-sm px-3.5 text-label',
				sm: 'h-[30px] gap-1.5 rounded-xs px-2.5 text-desc font-medium',
			},
			width: { auto: '', full: 'w-full' },
		},
		defaultVariants: { tone: 'primary', size: 'md', width: 'auto' },
	}
)

export interface DsButtonProps
	extends ButtonHTMLAttributes<HTMLButtonElement>,
		VariantProps<typeof buttonVariants> {
	icon?: ReactNode
}

/** Text button (DESIGN.md §4). One primary per view. */
export const Button = forwardRef<HTMLButtonElement, DsButtonProps>(
	function Button(
		{ tone, size, width, icon, className, children, type = 'button', ...props },
		ref
	) {
		return (
			<button
				ref={ref}
				type={type}
				className={cn(buttonVariants({ tone, size, width }), className)}
				{...props}
			>
				{icon ? <span className="-ms-0.5 inline-flex">{icon}</span> : null}
				{children}
			</button>
		)
	}
)

/** Square 32px icon-only button. Ghost for row actions, secondary for toolbars. */
export const IconButton = forwardRef<
	HTMLButtonElement,
	ButtonHTMLAttributes<HTMLButtonElement> & {
		tone?: 'ghost' | 'secondary'
		label: string
	}
>(function IconButton(
	{ tone = 'ghost', label, className, children, type = 'button', ...props },
	ref
) {
	return (
		<button
			ref={ref}
			type={type}
			aria-label={label}
			title={label}
			className={cn(
				'inline-flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-sm outline-none transition-[transform,background-color,color] duration-150 hover:bg-surface hover:text-foreground focus-visible:ring-2 focus-visible:ring-foreground-tertiary/40 active:scale-[0.94] disabled:pointer-events-none disabled:opacity-50',
				tone === 'ghost'
					? 'text-foreground-tertiary'
					: 'bg-surface text-foreground',
				className
			)}
			{...props}
		>
			{children}
		</button>
	)
})
